/**
 * The board canvas (R2c, design note 4): the page view of the board drawn with the engine's SVG
 * fragments (`ElementLayer`), and the interaction on top of it. The pointer gestures (select and
 * move, resize, scale, rotate, marquee, draw shapes, notes and frames, connect, re-attach connector
 * ends, pen and highlighter, erase, pan) are one file each in `./gestures`; this component only
 * dispatches the pointer to them (a press stays "pressed" until the pointer has moved 4 screen
 * pixels, Escape cancels any of them) and draws the overlay: the hover outline, the selection with
 * its handles (following a gesture's preview), the gesture's draft, snap guides and drop targets.
 * It also keeps the keys (tools, tool lock, typing into the selected element, the view keys, the
 * shortcuts), the text box, the selection bar (`SelectionBar`: the selection's styles next to it),
 * the hint on an empty page, shapes dragged in from the library, the clipboard, the canvas menu, pan
 * and zoom. During a gesture only the editor's own view changes;
 * when it ends, one engine command makes the change, one undo step. The gesture's preview stays
 * until that command's change has arrived through the page KDM state, and goes in the same frame its
 * result is shown (no flicker).
 */
import { useCallback, useEffect, useImperativeHandle, useMemo, useRef, useState, type ReactElement, type Ref } from 'react'
import { flushSync } from 'react-dom'
import { Button, ICON_STROKE, toast, useFrameShortcuts, useKitEditor, withObjectLease, type KitPresenceRange, type KitCanvasHandle, type Strings } from '@kition/base/editor'
import { LockIcon } from '@kition/tessera/icons/react'
import { Collaboration } from './Collaboration'
import { CommentPins, type PlaceRequest } from './CommentPins'
import { clampCamera, type Camera } from '../board/viewState'
import { boardScope } from '../board/leases'
import * as clipboard from '../board/clipboard'
import { PicturesUnavailable } from '../board/pictures'
import { anchorPoint, center, contains, distance, grow, nearestEdgeAnchor, offset, rotate, segmentIn, union, type Point, type Rect } from '../board/geometry'
import { HIT_MARGIN, pick } from '../board/hit'
import { outlinePath, rayAnchor } from '../board/outline'
import type { Route, RouteRequest } from '../board/route'
import { ElementLayer, type Viewport } from '../board/layer'
import { controlLanes, graphOf, isBranch, isMindNode, walk, withSubtrees, type ArrowKey, type MindDrop } from '../board/mindmap'
import { frameAt, isBindable, isBoxed, type BoardElement } from '../board/model'
import type { Handle, SnapGuide } from '../board/snap'
import type { BoardSync, TextFrame } from '../board/sync'
import { handleCursor, handlePoint } from '../board/resize'
import { readStyleAnswer, strokeWidth, styleFor, styleParams, type Style, type StyleAnswer, type Swatch } from '../board/style'
import type { ShapeDrag } from '../panels/ShapeLibrary'
import { TOOL_KEYS, type Tool } from '../tools'
import { CanvasMenu, type CanvasAction, type CanvasMenuState } from './CanvasMenu'
import { Minimap, type DocumentArea, type ViewportStore } from './Minimap'
import { marksOf, sendMarks, type TextMark } from '../board/marks'
import { textCommit, writtenLive } from '../board/textCommit'
import { strokeCss, TextEditor, type EditFrame, type TextEditing, type TextStyleBar } from './TextEditor'
import { SelectionBar, alignParams, type BarActions, type BarSelection } from './SelectionBar'
import { downBend, type BendHandle } from './gestures/bend'
import { downBrush } from './gestures/brush'
import { downConnect } from './gestures/connect'
import { clickBox, downDraw } from './gestures/draw'
import { downErase } from './gestures/erase'
import { downMindMove } from './gestures/mindmove'
import { downMove } from './gestures/move'
import { NudgeRun } from './gestures/nudge'
import { EdgeScroller } from './edgeScroll'
import { downPan } from './gestures/pan'
import { downPen } from './gestures/pen'
import { downText, placeMindMap } from './gestures/place'
import { downResize } from './gestures/resize'
import { downRotate, ROTATE_CURSOR } from './gestures/rotate'
import { downScale } from './gestures/scale'
import { downTerminal } from './gestures/terminal'
import { createdOf, DRAG_THRESHOLD, targetHint, type ConnectHint, type Draft, type EndTarget, type Gesture, type GestureContext, type PointerInput, type SelectionPreview } from './gestures/types'

export type { Tool }

export type BoardCanvasApi = {
  /** The editor's keys; answers whether it handled the key. */
  keyDown: (event: KeyboardEvent) => boolean
  /** Adds a mind-map branch to `node` (or a sibling beside it), selected and ready to type into. */
  grow: (node: string, sibling: boolean) => void
  /** Opens the text box on an element (a card's caption, a label). */
  edit: (id: string) => void
  /** Gives the keys back to the canvas (after a dialog or a panel placed something). */
  focus: () => void
  /** The open text box's element and the words selected in it, or null (no box, or a caret only). */
  textQuote: () => { id: string; text: string } | null
  /** The element that holds the keys when nothing else does (the frame's `keyboardHome`). */
  element: () => HTMLElement | null
  /** A library cell dragged over the page: previewed over the canvas, made where it is let go there. */
  libraryDrag: (drag: ShapeDrag) => void
  /** The centre of the place nearest the middle of the view where a box of `size` covers nothing on the shown page. */
  freeSpot: (size: { w: number; h: number }) => Point
  /** Scrolls the view, zooming out only when it must, so `area` is whole in it; nothing when it already is. */
  reveal: (area: Rect) => void
  /** Edit › Cut, Copy, Paste and Select all: what Cmd/Ctrl+X, C, V and A do (a paste goes to the middle of the view). */
  cut: () => void
  copy: () => void
  paste: () => void
  selectAll: () => void
  /** Edit › Duplicate and Delete, Arrange › Group and Ungroup on the selection: what Cmd/Ctrl+D, Delete, Cmd/Ctrl+G and Cmd/Ctrl+Shift+G do. */
  duplicate: () => void
  remove: () => void
  group: () => void
  ungroup: () => void
}

type Props = {
  sync: BoardSync
  page: string | null
  run: (command: string, params: Record<string, unknown>) => Promise<string | null>
  /** A reading command (`edit.copy`), also in a read-only board; answers parsed JSON or null. */
  query: (command: string, params: Record<string, unknown>) => Promise<unknown>
  tool: Tool
  shapeKind: string
  /** What the drawing tools give new elements, and the highlighter its strokes. */
  drawStyle: Style
  highlightStyle: Style
  onTool: (tool: Tool) => void
  /** Tool lock (Q): a drawing tool stays after it made something. */
  toolLock: boolean
  onToolLock: () => void
  readOnly: boolean
  selection: readonly string[]
  onSelection: (ids: string[]) => void
  onZoom: (zoom: number) => void
  area: DocumentArea | null
  revision: number
  render: (x: number, y: number, scale: number, width: number, height: number) => Promise<Uint8Array>
  /** Keeps a pasted or dropped picture in the host's asset store (refused where the host keeps none). */
  keepPicture: clipboard.KeepPicture
  /** Whether the minimap is shown (View › Minimap); shown when not given. */
  minimap?: boolean
  /** The view to open with (the person's kept view), kept to the page's content; the content fitted when absent. */
  initialView?: Camera | null
  /** Hears every change of the view (pan, zoom, resize). */
  onView?: () => void
  /** The person may comment (a read-only board too, for a person who may only comment). */
  canComment: boolean
  /** New comment from the canvas: on the selection (or the words selected in the text box), or at a point of the board. */
  onComment: (at: Point | null) => void
  /** New comment asks for a place: a press on the board answers it (Escape cancels). */
  place: PlaceRequest | null
  t: Strings
  handle: Ref<KitCanvasHandle>
  api: Ref<BoardCanvasApi>
}

const MIN_ZOOM = 0.05
const MAX_ZOOM = 4
/** How far one Ctrl/Cmd+wheel event zooms at most: 10%. */
const WHEEL_ZOOM_STEP = 0.1
/** The key that turns tool lock on and off. */
const LOCK_KEY = 'q'
const HANDLES: readonly Handle[] = ['north-west', 'north', 'north-east', 'east', 'south-east', 'south', 'south-west', 'west']
const CONNECTION_HANDLES: Array<{ side: string; anchor: [number, number]; normal: Point }> = [
  { side: 'north', anchor: [0.5, 0], normal: { x: 0, y: -1 } },
  { side: 'east', anchor: [1, 0.5], normal: { x: 1, y: 0 } },
  { side: 'south', anchor: [0.5, 1], normal: { x: 0, y: 1 } },
  { side: 'west', anchor: [0, 0.5], normal: { x: -1, y: 0 } },
]

/** How near (screen pixels) a connector end snaps to a side midpoint, or meets the outline under the pointer. */
const CONNECT_SNAP = 16
/** How near (screen pixels) the select tool's pointer comes to a shape's edge before its side midpoints show. */
const EDGE_REACH = 12
/** A selected connector's segment shorter than this (screen pixels) has no middle point to drag. */
const MIN_SEGMENT = 24
/** The room (board units) kept between something placed in free space and what is on the page, and how far the search goes (rings of spots). */
const FREE_GAP = 40
const FREE_RINGS = 12
/** How far (screen pixels) a segment's middle point keeps from the connector's label: its radius and a little room. */
const LABEL_CLEAR = 7
/** How far above a frame (board units) its title line can reach, for a press on an untitled frame's title. */
const FRAME_TITLE_REACH = 48
/** How wide (board units) an untitled frame's title target is: its placeholder, "Double-click to name". */
const UNTITLED_WIDTH = 140
/** The arrow keys' nudge directions (1 unit, Shift 10). */
/** The eraser's round cursor (screen pixels). */
const ERASER_RADIUS = 8
const ARROWS: Record<string, Point> = { ArrowLeft: { x: -1, y: 0 }, ArrowRight: { x: 1, y: 0 }, ArrowUp: { x: 0, y: -1 }, ArrowDown: { x: 0, y: 1 } }
/** A run of nudges whose last key's release never came lands after this long without a nudge (ms). */
const NUDGE_IDLE = 2000

/** The gesture under way: the pointer it holds, where it was pressed, and whether it has started to drag. */
type Active = { gesture: Gesture; pointerId: number; start: Point; dragging: boolean; svg: Element; before: readonly string[]; waiting?: boolean; finishAt?: PointerInput; dropLease?: () => void }

/** Where the overlay draws the selection's frame and the hover outline (board coordinates), for the tests' `overlay()`. */
/** The shared stacking-order command of each place an element can go (the commands standard's ids). */
const ORDER_COMMAND = { front: 'arrange.bringToFront', forward: 'arrange.bringForward', backward: 'arrange.sendBackward', back: 'arrange.sendToBack' } as const

type OverlayInfo = { selection: { box: Rect; rotation: number } | null; hover: { id: string; box: Rect } | null; handles: number }

/** How far `p` is from the edge of the box `r` turned by `rotation` (0 on it, inside or out). */
function edgeDistance(r: Rect, rotation: number, p: Point): number {
  const local = rotate(p, center(r), -rotation)
  const dx = Math.max(r.x0 - local.x, 0, local.x - r.x1)
  const dy = Math.max(r.y0 - local.y, 0, local.y - r.y1)
  if (dx > 0 || dy > 0) return Math.hypot(dx, dy)
  return Math.min(local.x - r.x0, r.x1 - local.x, local.y - r.y0, r.y1 - local.y)
}

const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error))

function selectionBox(sync: BoardSync, layer: ElementLayer | null, ids: readonly string[]): Rect | null {
  let out: Rect | null = null
  for (const id of ids) {
    const element = sync.view.elements.get(id)
    // A selection may name an element whose change has not reached the page yet.
    if (element) out = union(out, layer?.worldBox(id) ?? sync.view.bounds(element))
  }
  return out
}

/** The element ids a command's answer names as made or changed (`created`, `moved`, `updated`). */
function touchedBy(answer: Record<string, unknown> | null): string[] {
  if (!answer) return []
  return ['created', 'moved', 'updated'].flatMap((key) => {
    const ids = answer[key]
    return Array.isArray(ids) ? ids.filter((id): id is string => typeof id === 'string') : []
  })
}

/** Whether `target` is a field that keeps its own clipboard. */
function typingIn(target: EventTarget | null): boolean {
  return (target as Element | null)?.closest?.('input, textarea, select, [contenteditable]:not([contenteditable="false"])') != null
}

/**
 * Whether a character typed with `element` the single selection starts its text: a shape, a sticky note, a text and a mind-map node take every printable
 * character, the lower-case tool letters and `?` included (the header's button still shows the
 * shortcuts). A frame, a connector, a stroke, a picture or a card takes none, nor does a shape the
 * engine gives no place for a label, so there the letters pick tools.
 */
function takesTyping(element: BoardElement | undefined): boolean {
  return element != null && !element.locked && (element.kind === 'text' || element.kind === 'shape')
}

export function BoardCanvas(props: Props) {
  const shortcuts = useFrameShortcuts()
  const { host } = useKitEditor()
  const liveText = host.init.capabilities.includes('live-editing')
  const [textRange, setTextRange] = useState<KitPresenceRange | null>(null)
  const { sync, page, run, tool, shapeKind, onTool, readOnly, selection, onSelection, onZoom, t } = props
  const container = useRef<HTMLDivElement>(null)
  const world = useRef<SVGGElement>(null)
  const elementsRoot = useRef<SVGGElement>(null)
  const layerRef = useRef<ElementLayer | null>(null)
  const viewport = useRef<Viewport>({ x: 0, y: 0, zoom: 1, width: 0, height: 0 })
  const listeners = useRef(new Set<() => void>())
  const [zoom, setZoom] = useState(1)
  const [draft, setDraft] = useState<Draft | null>(null)
  const draftNow = useRef(draft)
  draftNow.current = draft
  const [guides, setGuides] = useState<SnapGuide[]>([])
  /** The frames a move under way drops its elements into. */
  const [drops, setDrops] = useState<string[]>([])
  /** Where a dragged mind-map node would go: the drop indicator. */
  const [mindDrop, setMindDropState] = useState<MindDrop | null>(null)
  const mindDropNow = useRef(mindDrop)
  mindDropNow.current = mindDrop
  /** The eraser's round cursor, placed as the pointer goes without a React render. */
  const eraserRing = useRef<SVGCircleElement | null>(null)
  /** Space went down and nothing used it yet (a pan): let go, it folds the selected mind-map branch. */
  const spaceTap = useRef(false)
  /** Where a gesture under way previews the selection (the overlay follows it). */
  const [preview, setPreview] = useState<SelectionPreview | null>(null)
  /** The element under the pointer with the select tool. */
  const [hover, setHover] = useState<string | null>(null)
  /** The shape a connector end would go to, or whose side midpoints the select tool shows. */
  const [connectHint, setConnectHintState] = useState<ConnectHint | null>(null)
  const connectHintNow = useRef(connectHint)
  connectHintNow.current = connectHint
  const setConnectHint = useCallback((next: ConnectHint | null) => {
    const now = connectHintNow.current
    if (now?.element === next?.element && now?.side === next?.side && now?.mode === next?.mode) return
    connectHintNow.current = next
    setConnectHintState(next)
  }, [])
  /** The selected connectors as the engine draws them (their corners and path), for their selected look. */
  const [selectedRoutes, setSelectedRoutes] = useState<ReadonlyMap<string, Route>>(new Map())
  const selectedRoutesNow = useRef(selectedRoutes)
  selectedRoutesNow.current = selectedRoutes
  const hoverNow = useRef(hover)
  hoverNow.current = hover
  /** The cursor of the gesture that is dragging (null: the tool's). */
  const [gestureCursor, setGestureCursor] = useState<string | null>(null)
  const gestureCursorNow = useRef(gestureCursor)
  gestureCursorNow.current = gestureCursor
  /**
   * The dragging gesture's cursor, drawn in the same step as the preview it goes with (a flip turns
   * it with the box): a change renders at once, not with the pointer move's later render.
   */
  const showGestureCursor = (next: string | null) => {
    if (next === gestureCursorNow.current) return
    gestureCursorNow.current = next
    flushSync(() => setGestureCursor(next))
  }
  /** Whether a gesture has started to drag (the selection bar and the empty page's hint wait). */
  const [dragActive, setDragActive] = useState(false)
  /** The selection's styles for the selection bar (`element.getStyle`), for the selection they were asked for. */
  const [barStyle, setBarStyle] = useState<{ key: string; value: StyleAnswer } | null>(null)
  const [spaceHeld, setSpaceHeld] = useState(false)
  const [editing, setEditing] = useState<TextEditing | null>(null)
  /** The text box's sessions so far (each box opened is a new one). */
  const sessions = useRef(0)
  /**
   * What a new text is made with before it exists: the engine's default text size, line height per
   * unit of size and CSS family (`textMetrics`), the text colour and the palette (`element.getStyle`
   * of a text). Asked for once; the values here only stand in until the answers come.
   */
  const textDefaults = useRef<{ fontSize: number; ratio: number; css: string; color: string; palette: Swatch[] }>({ fontSize: 20, ratio: 1.25, css: 'sans-serif', color: 'ink', palette: [] })
  /** The edited element's text colour as the engine answers it (`element.getStyle`), for the bar. */
  const [editStyle, setEditStyle] = useState<{ id: string; color: string | null } | null>(null)
  const [tick, setTick] = useState(0)
  const active = useRef<Active | null>(null)
  /**
   * The group a double-click drilled into: a press on one of its members selects that
   * member, not the group; Escape goes back up a level. It ends once the selection leaves it.
   */
  const focusGroup = useRef<string | null>(null)
  /** The arrow-key nudges under way (one undo step when the last arrow is let go), and the arrows held. */
  const nudge = useRef<NudgeRun | null>(null)
  const nudgeTimer = useRef<number | null>(null)
  const arrowsHeld = useRef(new Set<string>())
  /** The last pointer sample (client point, event time) for the pointer's speed. */
  const sample = useRef<{ x: number; y: number; t: number; speed: number } | null>(null)
  /** The last pointer input of the gesture under way, for edge scrolling while the pointer rests. */
  const lastInput = useRef<PointerInput | null>(null)
  const edgeRef = useRef<EdgeScroller | null>(null)
  /** A hovered connector's line as the engine draws it (`connector.getRoute`), for its hover outline. */
  const [hoverRoute, setHoverRoute] = useState<{ id: string; path: string } | null>(null)
  const overlayInfo = useRef<OverlayInfo>({ selection: null, hover: null, handles: 0 })
  /** The last pointer events, for a failing flow test to show. */
  const trace = useRef<string[]>([])
  const note = (entry: string) => {
    trace.current.push(entry)
    if (trace.current.length > 24) trace.current.shift()
  }
  const space = useRef(false)
  const latest = useRef(props)
  latest.current = props
  const editingNow = useRef(editing)
  /**
   * The element the person has just finished with: its text box closed (Enter, Escape, a press
   * elsewhere), or a menu of the selection bar closed (a choice, or Escape). While it stays the
   * selection, a typed letter is a tool key again, so a note just written and a tool letter pressed
   * next (N for the next note) do not replace what was written. A press on the canvas or another
   * selection ends it.
   */
  const afterEdit = useRef<string | null>(null)
  /** Commits and closes the open text box (`TextEditor`'s `commitRef`). */
  const commitEditor = useRef<(() => void) | null>(null)
  editingNow.current = editing
  // The words selected in the open text box, for a new comment's quote.
  const quote = useRef<{ id: string; text: string } | null>(null)
  if (!editing?.id) quote.current = null
  /** Where the pointer is over the canvas (client coordinates), for a paste; null outside it. */
  const pointer = useRef<Point | null>(null)
  /** A Cmd/Ctrl+V waiting for the browser's paste event; `handled` once one of the two pasted. */
  const pasteKey = useRef<{ at: Point; handled: boolean } | null>(null)
  /** The canvas menu: where it opened (in the board too), and the elements it is on (null: the empty canvas). */
  const [menu, setMenu] = useState<{ at: Point; world: Point; ids: string[] | null } | null>(null)
  /** The paste and drop of this render, for the page's listeners and the test hooks. */
  const clip = useRef<{ paste: (from: clipboard.Carried, at: Point | null) => void; drop: (files: File[], clientX: number, clientY: number) => void }>({ paste: () => undefined, drop: () => undefined })
  /** The Edit menu's Cut, Copy, Paste and Select all of this render (`BoardCanvasApi`). */
  const editRows = useRef<Omit<BoardCanvasApi, 'keyDown' | 'grow' | 'edit' | 'focus' | 'element' | 'libraryDrag' | 'freeSpot' | 'reveal' | 'textQuote'> | null>(null)

  const store = useMemo<ViewportStore>(
    () => ({
      get: () => {
        const v = viewport.current
        return v.width ? v : null
      },
      subscribe: (listener) => {
        listeners.current.add(listener)
        return () => listeners.current.delete(listener)
      },
    }),
    [],
  )

  /** Applies the view: one transform on the world group, culling in the layer; no React render. */
  const applyView = useCallback((next: Partial<Viewport>) => {
    const v = { ...viewport.current, ...next }
    v.zoom = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, v.zoom))
    const zoomChanged = v.zoom !== viewport.current.zoom
    viewport.current = { ...v }
    world.current?.setAttribute('transform', `scale(${v.zoom}) translate(${-v.x} ${-v.y})`)
    layerRef.current?.render(viewport.current)
    for (const listener of listeners.current) listener()
    latest.current.onView?.()
    if (zoomChanged) {
      setZoom(v.zoom)
      latest.current.onZoom(v.zoom)
    }
  }, [])

  const toWorld = useCallback((clientX: number, clientY: number): Point => {
    const box = container.current?.getBoundingClientRect()
    const v = viewport.current
    return { x: v.x + (clientX - (box?.left ?? 0)) / v.zoom, y: v.y + (clientY - (box?.top ?? 0)) / v.zoom }
  }, [])

  const toScreen = useCallback((p: Point): Point => {
    const v = viewport.current
    return { x: (p.x - v.x) * v.zoom, y: (p.y - v.y) * v.zoom }
  }, [])

  const contentBox = useCallback(() => {
    const pageView = sync.view.page(layerRef.current?.pageId ?? sync.view.pages[0]?.id)
    let out: Rect | null = null
    for (const id of pageView?.elements ?? []) out = union(out, layerRef.current?.worldBox(id) ?? null)
    return out
  }, [sync])


  /** Shows `area` whole in the view, zoomed in no further than `max`. */
  const show = useCallback(
    (area: Rect, max = 1) => {
      const v = viewport.current
      if (!v.width || !v.height) return
      const w = Math.max(1, area.x1 - area.x0)
      const h = Math.max(1, area.y1 - area.y0)
      const z = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, Math.min((v.width - 80) / w, (v.height - 80) / h, max)))
      applyView({ zoom: z, x: area.x0 + w / 2 - v.width / z / 2, y: area.y0 + h / 2 - v.height / z / 2 })
    },
    [applyView],
  )

  const zoomAt = useCallback(
    (factor: number, at?: Point) => {
      const v = viewport.current
      const screen = at ?? { x: v.width / 2, y: v.height / 2 }
      const before = { x: v.x + screen.x / v.zoom, y: v.y + screen.y / v.zoom }
      const z = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, v.zoom * factor))
      applyView({ zoom: z, x: before.x - screen.x / z, y: before.y - screen.y / z })
    },
    [applyView],
  )

  useImperativeHandle(
    props.handle,
    () => ({
      view: () => ({ ...viewport.current }),
      fit: () => {
        const box = contentBox()
        if (box) show(box)
      },
      show: (area) => show(area),
      zoomTo: (z) => zoomAt(z / viewport.current.zoom),
      zoomBy: (factor) => zoomAt(factor),
      panTo: (x, y) => applyView({ x, y }),
      redraw: () => applyView({}),
      retryRender: async () => true,
    }),
    [applyView, contentBox, show, zoomAt],
  )

  /** Gives the keys to the canvas when nothing in the editor holds them. */
  const takeKeys = useCallback(() => {
    const focused = document.activeElement
    if (!focused || focused === document.body || focused === document.documentElement) container.current?.focus({ preventScroll: true })
  }, [])

  // The layer over the page KDM state; the engine's changes redraw what they touched.
  useEffect(() => {
    const root = elementsRoot.current
    if (!root) return undefined
    const layer = new ElementLayer(root, sync)
    layerRef.current = layer
    layer.showPage(latest.current.page)
    const box = container.current
    const size = () => {
      if (!box) return
      applyView({ width: box.clientWidth, height: box.clientHeight })
    }
    size()
    const first = contentBox()
    const kept = latest.current.initialView
    if (kept) applyView(clampCamera(kept, viewport.current, first, MIN_ZOOM, MAX_ZOOM))
    else if (first) show(first)
    // The board just opened: its keys work at once, nothing clicked first.
    box?.focus({ preventScroll: true })
    const observer = new ResizeObserver(size)
    if (box) observer.observe(box)
    const stop = sync.subscribe((changed) => {
      layer.refresh(changed)
      // A selected element another writer deleted leaves the selection.
      const kept = latest.current.selection.filter((id) => sync.view.elements.has(id))
      if (kept.length !== latest.current.selection.length) latest.current.onSelection(kept)
      setTick((value) => value + 1)
      // An agent's change (or an undo from a panel) may have taken away what held the keys: the
      // canvas takes them, unless something outside the editor's page has them.
      if (document.hasFocus() && !editingNow.current) takeKeys()
    })
    ;(window as BoardWindow).kitBoard = {
      viewport: () => ({ ...viewport.current }),
      setViewport: (next) => applyView(next),
      mounts: () => layer.mounts,
      resetMounts: () => {
        layer.mounts = 0
      },
      fragmentRequests: () => sync.fragments.requests,
      shown: () => [...root.children].map((node) => (node as SVGGElement).dataset.id ?? ''),
      worldBox: (id) => layer.worldBox(id),
      endPoints: (id) => {
        const element = sync.view.elements.get(id)
        return element?.kind === 'connector' ? sync.view.route(element) : []
      },
      selection: () => [...latest.current.selection],
      parent: (id) => sync.view.elements.get(id)?.parent ?? null,
      trace: () => trace.current.slice(-12),
      textMetrics: (request) => sync.textMetrics(request),
      pictureUrl: (ref) => sync.pictureUrl(ref),
      move: async (ids, dx, dy) => {
        const started = performance.now()
        await commitRef.current('element.move', { ids, delta: [dx, dy] })
        return performance.now() - started
      },
      paste: (files, text) => clip.current.paste({ files, text: text ?? null, stale: false, read: text != null }, null),
      drop: (files, clientX, clientY) => clip.current.drop(files, clientX, clientY),
      hover: () => hoverNow.current,
      gesture: () => (active.current ? { type: active.current.gesture.type, phase: active.current.dragging ? 'dragging' : 'pressed' } : null),
      overlay: () => structuredClone(overlayInfo.current),
      edgeScroll: () => edgeRef.current?.state() ?? null,
      connectHint: () => {
        const hint = connectHintNow.current
        const element = hint ? sync.view.elements.get(hint.element) : null
        const box = element ? sync.view.rect(element) : null
        if (!hint || !element || !box) return null
        return { ...hint, points: CONNECTION_HANDLES.map((item) => ({ side: item.side, ...sync.view.boundPoint(element, box, item.anchor) })) }
      },
      draft: () => {
        const now = draftNow.current
        return now?.type === 'routes' ? structuredClone(now.routes.map(({ svg: _svg, ...route }) => route)) : null
      },
      routes: async (request) => (await sync.routes(request)).map(({ svg: _svg, ...route }) => route),
      selectedRoute: (id) => {
        const route = selectedRoutesNow.current.get(id)
        return route ? structuredClone({ points: route.points, path: route.path }) : null
      },
      mindDrop: () => {
        const drop = mindDropNow.current
        return drop ? structuredClone(drop) : null
      },
      penDraft: () => {
        const now = draftNow.current
        return now?.type === 'pen' ? structuredClone({ points: now.points, color: now.color, width: now.width, opacity: now.opacity }) : null
      },
    }
    return () => {
      stop()
      observer.disconnect()
      layerRef.current = null
      delete (window as BoardWindow).kitBoard
    }
  }, [applyView, contentBox, show, sync, takeKeys])

  // What a new text is made with: the engine's text size, line height and family, the palette.
  useEffect(() => {
    let current = true
    void (async () => {
      const answer = readStyleAnswer(await latest.current.query('element.getStyle', { kind: 'text' }).catch(() => null))
      const fontSize = Number(answer?.style.fontSize ?? textDefaults.current.fontSize)
      const metrics = JSON.parse(await sync.textMetrics(JSON.stringify({ texts: [{ text: '', size: fontSize }] }))) as { results: Array<{ lineHeight: number; css: string }> }
      const result = metrics.results[0]
      if (!current) return
      textDefaults.current = {
        fontSize,
        ratio: result ? result.lineHeight / fontSize : textDefaults.current.ratio,
        css: result?.css ?? textDefaults.current.css,
        color: typeof answer?.style.strokeColor === 'string' ? answer.style.strokeColor : textDefaults.current.color,
        palette: answer?.palette ?? [],
      }
    })().catch(() => undefined)
    return () => {
      current = false
    }
  }, [sync])

  // The element whose text box is open is drawn without its text (the box shows it).
  const editingId = editing?.id ?? null
  useEffect(() => {
    layerRef.current?.setEditing(editingId)
    return () => layerRef.current?.setEditing(null)
  }, [editingId])

  // A box whose element went (another writer deleted it) closes without committing.
  useEffect(() => {
    if (editing?.id != null && !sync.view.elements.has(editing.id)) {
      setEditing(null)
      host.notify({ level: 'info', title: t('editedObjectRemoved') })
    }
  }, [editing, host, sync, t, tick])

  // The edited element's text colour for the bar, again after each change of the board.
  useEffect(() => {
    if (!editingId) return undefined
    let current = true
    void Promise.resolve(latest.current.query('element.getStyle', { ids: [editingId] }))
      .then((answer) => {
        const style = readStyleAnswer(answer)?.style
        if (current) setEditStyle({ id: editingId, color: typeof style?.strokeColor === 'string' ? style.strokeColor : null })
      })
      .catch(() => undefined)
    return () => {
      current = false
    }
  }, [editingId, tick])

  // The selection's styles for the selection bar, again after each change of the board.
  const selectionKey = selection.join(',')
  useEffect(() => {
    if (!selectionKey || readOnly) return undefined
    let current = true
    void Promise.resolve(latest.current.query('element.getStyle', { ids: selectionKey.split(',') }))
      .then((answer) => {
        const value = readStyleAnswer(answer)
        if (current && value) setBarStyle({ key: selectionKey, value })
      })
      .catch(() => undefined)
    return () => {
      current = false
    }
  }, [readOnly, selectionKey, props.revision])

  // The selected connectors as the engine draws them, again after each change of the board.
  const connectorKey = selection.filter((id) => sync.view.elements.get(id)?.kind === 'connector').join(',')
  useEffect(() => {
    if (!connectorKey) {
      setSelectedRoutes(new Map())
      return undefined
    }
    let current = true
    void sync
      .routes({ connectors: connectorKey.split(',').map((id) => ({ id })) })
      .then((routes) => {
        if (current) setSelectedRoutes(new Map(routes.flatMap((route) => (route.id ? [[route.id, route] as const] : []))))
      })
      .catch(() => undefined)
    return () => {
      current = false
    }
  }, [connectorKey, sync, tick])

  // Another selection ends the "just edited" state of the element whose text box closed.
  useEffect(() => {
    if (afterEdit.current && !(selection.length === 1 && selection[0] === afterEdit.current)) afterEdit.current = null
  }, [selection])

  // A selection outside the group drilled into leaves it.
  useEffect(() => {
    const group = focusGroup.current
    if (group && !(selection.length && selection.every((id) => within(id, group)))) focusGroup.current = null
  }, [selection])

  // A hovered connector is outlined along its real route, asked of the engine once per change.
  const hoveredConnector = hover && sync.view.elements.get(hover)?.kind === 'connector' ? hover : null
  useEffect(() => {
    if (!hoveredConnector) {
      setHoverRoute(null)
      return undefined
    }
    let current = true
    void sync
      .routes({ connectors: [{ id: hoveredConnector }] })
      .then((routes) => {
        const path = routes[0]?.path
        if (current && path) setHoverRoute({ id: hoveredConnector, path })
      })
      .catch(() => undefined)
    return () => {
      current = false
    }
  }, [hoveredConnector, sync, tick])

  // Another page: the selection does not come along, and each page keeps its own view (where it
  // was left; a page not shown yet shows its content, and an empty one opens where the view is).
  const pageViews = useRef(new Map<string, Pick<Viewport, 'x' | 'y' | 'zoom'>>())
  useEffect(() => {
    const layer = layerRef.current
    if (layer && layer.pageId !== page) {
      const v = viewport.current
      if (layer.pageId) pageViews.current.set(layer.pageId, { x: v.x, y: v.y, zoom: v.zoom })
      layer.showPage(page)
      onSelection([])
      const kept = page ? pageViews.current.get(page) : undefined
      if (kept) applyView(kept)
      else {
        const box = contentBox()
        if (box) show(box)
      }
    }
  }, [applyView, contentBox, onSelection, page, show])

  /**
   * Runs one engine command, then shows its change; `done` drops the gesture's preview in the same
   * frame. A refused command answers null; `refused` hears the engine's reason.
   */
  const commit = useCallback(
    async (command: string, params: Record<string, unknown>, done?: () => void, refused?: (reason: string) => void) => {
      let result: string | null = null
      const started = performance.now()
      try {
        result = await latest.current.run(command, params)
        note(`${command} ran in ${Math.round(performance.now() - started)} ms`)
      } catch (error) {
        done?.()
        console.warn(`[board] ${command} was refused: ${errorText(error)}`)
        refused?.(errorText(error))
        return null
      }
      let answer: Record<string, unknown> | null = null
      try {
        answer = result ? (JSON.parse(result) as Record<string, unknown>) : null
      } catch {
        answer = null
      }
      await sync.pull(touchedBy(answer))
      note(`${command} shown after ${Math.round(performance.now() - started)} ms`)
      done?.()
      return answer
    },
    [sync],
  )

  const commitRef = useRef(commit)
  commitRef.current = commit

  const clearPreview = useCallback(() => {
    layerRef.current?.setOverrides(new Map())
    layerRef.current?.setHidden([])
    layerRef.current?.setFaded([])
    layerRef.current?.setRaised([])
    setMindDropState(null)
    setDraft(null)
    setConnectHint(null)
    setGuides([])
    setDrops([])
    setPreview(null)
  }, [])

  /** The frame a new element at `p` goes into (the smallest one under it), if any. */
  const frameUnder = (p: Point) => {
    const view = sync.view
    const shownPage = view.page(layerRef.current?.pageId ?? view.pages[0]?.id)
    return shownPage ? (frameAt(view.framesOn(shownPage, new Set()), p)?.id ?? null) : null
  }

  const elementAt = (target: EventTarget | null): string | null => {
    const node = (target as Element | null)?.closest?.('[data-id]')
    return node && elementsRoot.current?.contains(node) ? node.getAttribute('data-id') : null
  }

  /** The topmost element painted at a client point (a captured pointer's events all target the canvas). */
  const elementUnder = (clientX: number, clientY: number, excluding: string | null): string | null => {
    for (const node of document.elementsFromPoint(clientX, clientY)) {
      const id = elementAt(node)
      if (id && id !== excluding) return id
    }
    return null
  }

  /**
   * A frame's title in the frame's own frame (board units from its top-left corner, unrotated): the
   * box of its glyphs as drawn, or for a frame without a title the start of the line its title would
   * take (where the overlay writes "Double-click to name"); null when the frame is not drawn.
   */
  const frameTitle = (id: string): Rect | null => {
    if (!layerRef.current?.node(id)) return null
    if (!sync.view.elements.get(id)?.text) return untitledFrameTitle(id)
    return textBox(id)
  }
  /** The box of the glyphs an element's fragment draws (its own frame), or null when it draws none. */
  const textBox = (id: string): Rect | null => {
    let out: Rect | null = null
    for (const text of layerRef.current?.node(id)?.querySelectorAll('text') ?? []) {
      const b = (text as SVGTextElement).getBBox()
      if (b.width > 0 && b.height > 0) out = union(out, { x0: b.x, y0: b.y, x1: b.x + b.width, y1: b.y + b.height })
    }
    return out
  }
  /** Where an untitled frame's placeholder title goes (its own frame), from the engine's text frame of the frame. */
  const untitledFrameTitle = (id: string): Rect | null => {
    const area = sync.fragments.full.get(id)?.text?.area
    return area ? { x0: area.x0, y0: area.y0, x1: area.x0 + Math.min(area.x1 - area.x0, UNTITLED_WIDTH), y1: area.y1 } : null
  }

  /**
   * The element a press at a client point hits with the select tool (`board/hit.ts`): what is
   * painted there, a boxed element's outline within 4.5 screen pixels, the smallest hollow shape
   * around it; a frame by its line and title only; locked elements only with `locked` (else they are
   * the empty canvas).
   */
  const hitAt = (clientX: number, clientY: number, locked = false): string | null => {
    const layer = layerRef.current
    const v = viewport.current
    if (!layer) return null
    const p = toWorld(clientX, clientY)
    const margin = HIT_MARGIN / v.zoom
    const painted: string[] = []
    for (const node of document.elementsFromPoint(clientX, clientY)) {
      const id = elementAt(node)
      if (id && !painted.includes(id)) painted.push(id)
    }
    const near = () => {
      const ids = layer.query(grow({ x0: p.x, y0: p.y, x1: p.x, y1: p.y }, margin))
      // An untitled frame's title line is above its drawn box (and so outside its box in the index).
      const shownPage = sync.view.page(layer.pageId ?? sync.view.pages[0]?.id)
      const titled = (shownPage ? sync.view.framesOn(shownPage, new Set(ids)) : []).filter(({ box }) => p.x >= box.x0 - margin && p.x <= box.x1 + margin && p.y >= box.y0 - FRAME_TITLE_REACH && p.y <= box.y0)
      return [...titled.map((frame) => frame.id), ...ids]
    }
    const viewArea = (v.width / v.zoom) * (v.height / v.zoom)
    return pick({ view: sync.view, painted, near, shown: (id) => layer.node(id) != null, margin, viewArea, frameTitle, locked }, p)
  }

  /** What a press on element `id` selects: its outermost group, or inside the group drilled into, its member there. */
  const selectableIn = (id: string): string => {
    const view = sync.view
    const group = focusGroup.current
    if (group && view.elements.get(group)?.kind === 'group') {
      let current = id
      for (let depth = 0; depth < 64; depth += 1) {
        const parent = view.elements.get(current)?.parent
        if (!parent) break
        if (parent === group) return current
        current = parent
      }
    }
    return view.selectable(id)
  }

  /** Whether `id` is inside `container` (through `parent`, not `container` itself). */
  const within = (id: string, container: string): boolean => {
    let parent = sync.view.elements.get(id)?.parent ?? null
    for (let depth = 0; parent && depth < 64; depth += 1) {
      if (parent === container) return true
      parent = sync.view.elements.get(parent)?.parent ?? null
    }
    return false
  }

  /**
   * A connector end over `p`, on none of `excluding`: within 16 screen pixels of one of a
   * shape's four side midpoints it snaps there; else within 16 pixels of the outline under the
   * pointer it goes there (a shape with an outline of its own, a diamond or an ellipse, is pinned on
   * the ray from its centre through the pointer, design note 1.4; a box keeps the nearest edge);
   * deep inside an element it binds to the centre, and the engine faces it toward the other end (no
   * anchor); elsewhere it is free. Over an element only that element counts; the elements near the
   * pointer count when it is over none (just outside a shape's edge) or over a frame.
   */
  const endAt = (p: Point, client: { clientX: number; clientY: number }, excluding: readonly string[]): EndTarget => {
    const view = sync.view
    const reach = CONNECT_SNAP / viewport.current.zoom
    let hit: BoardElement | null = null
    for (const node of document.elementsFromPoint(client.clientX, client.clientY)) {
      const id = elementAt(node)
      if (!id || excluding.includes(id)) continue
      const element = view.elements.get(id)
      if (element && isBindable(element.kind) && view.rect(element)) hit = element
      break
    }
    const near = (layerRef.current?.query({ x0: p.x - reach, y0: p.y - reach, x1: p.x + reach, y1: p.y + reach }) ?? []).flatMap((id) => {
      const element = view.elements.get(id)
      return element && !excluding.includes(id) && isBindable(element.kind) ? [element] : []
    })
    // Over an element, only that one: an edge of one under it never takes the end from it. A frame
    // holds shapes, so over a frame the shapes near the pointer count too.
    const candidates = [...new Set(hit && hit.kind !== 'frame' ? [hit] : [...(hit ? [hit] : []), ...near])].flatMap((element) => {
      const box = view.rect(element)
      return box ? [{ element, box }] : []
    })
    let snap: { element: string; side: string; anchor: [number, number]; point: Point; d: number } | null = null
    let edge: { element: string; anchor: [number, number]; point: Point; d: number } | null = null
    for (const { element, box } of candidates) {
      for (const item of CONNECTION_HANDLES) {
        const at = view.boundPoint(element, box, item.anchor)
        const d = distance(at, p)
        if (d <= reach && (!snap || d < snap.d)) snap = { element: element.id, side: item.side, anchor: item.anchor, point: at, d }
      }
      const outline = view.outlineOf(element)
      const nearest = nearestEdgeAnchor(box, element.rotation, p)
      const anchor = (outline && rayAnchor(box, element.rotation, p)) || nearest.anchor
      const at = outline ? view.boundPoint(element, box, anchor) : nearest.point
      const d = distance(at, p)
      if (d <= reach && (!edge || d < edge.d)) edge = { element: element.id, anchor, point: at, d }
    }
    if (snap) return { element: snap.element, anchor: snap.anchor, point: snap.point, side: snap.side }
    if (edge) return { element: edge.element, anchor: edge.anchor, point: edge.point, side: null }
    const box = hit ? view.rect(hit) : null
    if (hit && box) return { element: hit.id, anchor: null, point: center(box), side: null }
    return { element: null, point: p }
  }

  /**
   * The shape whose side midpoints the select tool shows: an unlocked shape whose edge the
   * pointer is within 12 screen pixels of, inside or out (not a mind-map node, and not the one
   * selected shape, whose connection handles and resize handles are there already); over a shape,
   * only that shape; `side` is the midpoint under the pointer.
   */
  const pointsNear = (p: Point, over: string | null): ConnectHint | null => {
    const view = sync.view
    const zoom = viewport.current.zoom
    const reach = EDGE_REACH / zoom
    const selected = latest.current.selection
    let best: { element: BoardElement; box: Rect; d: number } | null = null
    // Over an element, only that one (a shape under it does not show its points through it).
    const ids = over ? [over] : (layerRef.current?.query({ x0: p.x - reach, y0: p.y - reach, x1: p.x + reach, y1: p.y + reach }) ?? [])
    for (const id of ids) {
      const element = view.elements.get(id)
      if (!element || element.kind !== 'shape' || element.locked || element.shapeStyle === 'mindNode' || (selected.length === 1 && selected[0] === id)) continue
      const box = view.rect(element)
      if (!box) continue
      const d = edgeDistance(box, element.rotation, p)
      if (d <= reach && (!best || d < best.d)) best = { element, box, d }
    }
    if (!best) return null
    const { element, box } = best
    const side = CONNECTION_HANDLES.find((item) => distance(view.boundPoint(element, box, item.anchor), p) <= 8 / zoom)?.side ?? null
    return { element: element.id, side, mode: 'hover' }
  }

  /**
   * Opens a new text whose first line is centred on `y`, starting at `x`: auto width (`width` null)
   * or a fixed width that wraps (the text tool dragged across).
   */
  const openNewText = useCallback((x: number, y: number, width: number | null) => {
    if (latest.current.readOnly) return
    const defaults = textDefaults.current
    const style = styleFor('text', latest.current.drawStyle)
    const lineHeight = Number(style.fontSize ?? defaults.fontSize) * defaults.ratio
    sessions.current += 1
    setEditing({ session: sessions.current, id: null, kind: 'new-text', value: '', marks: [], at: { x, y: y - lineHeight / 2 }, width, style })
  }, [])

  const openText = useCallback(
    /** Opens the text box on `id` (or a new text at `at`); `typed` replaces its text with a typed character, the caret after it. */
    (id: string | null, at?: Point, typed?: string) => {
      if (latest.current.readOnly) return
      if (!id) {
        if (at) openNewText(at.x, at.y, null)
        return
      }
      const element = sync.view.elements.get(id)
      if (!element || element.locked) return
      if (element.kind !== 'connector' && (!['shape', 'text', 'frame', 'card'].includes(element.kind) || !sync.view.rect(element))) return
      // The box goes where the engine lays the text out; a shape that takes no label has no place for it.
      if (!sync.fragments.full.get(id)?.text) return
      // A shape's label and a text take bold, italic and links; a Markdown one writes them as Markdown.
      // A typed character replaces the text, so the stored marks have nothing left to stand on.
      const rich = (element.kind === 'shape' || element.kind === 'text') && sync.textFormat(id) !== 'markdown'
      const marks = rich ? (typed == null ? marksOf(sync.textRuns(id)) : []) : null
      sessions.current += 1
      setEditing({ session: sessions.current, id, kind: element.kind as TextEditing['kind'], value: typed ?? element.text, opened: element.text, marks, typed: typed != null })
    },
    [openNewText, sync],
  )

  /**
   * The marks the box kept, after the text: one `text.mark` each, in the order they were made, in
   * UTF-16 offsets of the committed text (the engine has no command that writes a text and its
   * marks together, so each is an undo step of its own). A refused mark does not stop the others;
   * the person is told what was refused.
   */
  const commitMarks = useCallback(
    async (id: string, text: string, marks: readonly TextMark[]) => {
      const refused = await sendMarks(id, text, marks, async (params) => {
        let reason: string | null = null
        const answer = await commit('text.mark', params, undefined, (why) => {
          reason = why
        })
        return answer ? null : (reason ?? 'text.mark was refused')
      })
      if (refused.length) toast('error', latest.current.t('marksFailed'), refused.join('; '))
    },
    [commit],
  )

  const commitText = useCallback(
    (value: string, marks: readonly TextMark[]) => {
      const current = editing
      setEditing(null)
      afterEdit.current = current?.id ?? null
      // The keys go back to the canvas (Undo, Delete) once the box closes.
      container.current?.focus({ preventScroll: true })
      if (!current) return
      if (current.id == null) {
        if (!value.trim()) return
        const at = current.at ?? { x: 0, y: 0 }
        const parent = frameUnder(at)
        const style = current.style ?? {}
        // A fixed-width text stores its width and one line's height: its box grows with its lines.
        const lineHeight = Number(style.fontSize ?? textDefaults.current.fontSize) * textDefaults.current.ratio
        const frame = current.width != null ? { x: at.x, y: at.y, width: current.width, height: lineHeight } : { x: at.x, y: at.y }
        void commit('element.add', { elements: [{ kind: 'text', frame, text: value, ...styleParams(style), ...(parent ? { parent } : {}) }] }).then(async (answer) => {
          const created = (answer?.ids as string[] | undefined) ?? []
          if (created.length === 1) afterEdit.current = created[0]
          if (created.length) latest.current.onSelection(created)
          if (created.length === 1 && marks.length) await commitMarks(created[0], value, marks)
        })
        return
      }
      const element = sync.view.elements.get(current.id)
      if (!element) return
      const id = current.id
      const write = textCommit(liveText, current, value, element.text)
      if (write === 'stale') {
        toast('error', latest.current.t('labelChanged'), value)
        return
      }
      if (!write) {
        if (marks.length) void commitMarks(id, value, marks)
        return
      }
      void commit(write.command, write.params).then((answer) => {
        if (answer && marks.length) return commitMarks(id, value, marks)
      })
    },
    [commit, commitMarks, editing, liveText, sync],
  )

  /** Adds a branch to `node` (a child, or with `sibling` a sibling), selects it and opens its text. */
  const growMap = useCallback(
    (node: string, sibling: boolean, side?: 'left' | 'right') => {
      const params: Record<string, unknown> = { id: node }
      if (side) params.side = side
      void commit(sibling ? 'mindmap.addSibling' : 'mindmap.addChild', params).then((answer) => {
        const made = typeof answer?.id === 'string' ? answer.id : null
        if (!made) return
        latest.current.onSelection([made])
        window.setTimeout(() => openText(made), 0)
      })
    },
    [commit, openText],
  )

  /** Folds or unfolds the selected mind-map node's branch (Space): one with children, not a root. */
  const fold = () => {
    const ids = latest.current.selection
    if (latest.current.readOnly || editingNow.current || active.current || ids.length !== 1) return
    const graph = isMindNode(sync.view.elements.get(ids[0])) ? graphOf(sync.view, ids[0]) : null
    if (!graph || graph.root === ids[0] || !(graph.map.children.get(ids[0])?.length ?? 0) || sync.view.elements.get(ids[0])?.locked) return
    void commit('mindmap.collapse', { id: ids[0], collapsed: !sync.view.elements.get(ids[0])?.mindMapCollapsed })
  }
  const foldRef = useRef(fold)
  foldRef.current = fold

  /** Selects what a command made: its outermost elements (a frame's or a group's copy, not what is inside it). */
  const selectMade = (created: string[]) => {
    const made = new Set(created)
    const roots = created.filter((id) => !made.has(sync.view.elements.get(id)?.parent ?? ''))
    if (roots.length) latest.current.onSelection(roots)
  }

  /** The board point under the pointer, else the middle of the view. */
  const pointerWorld = (): Point => {
    const at = pointer.current
    if (at) return toWorld(at.x, at.y)
    const v = viewport.current
    return { x: v.x + v.width / v.zoom / 2, y: v.y + v.height / v.zoom / 2 }
  }

  /** The page commands that place something name: the one shown. */
  const onPage = (): Record<string, unknown> => (latest.current.page ? { page: latest.current.page } : {})

  // The clipboard (design note 4.3): every change is one engine command; a copy changes nothing.
  /** Copies `ids`; answers whether there is a copy, and tells the person when there is none. */
  const copyIds = async (ids: readonly string[]) => {
    const copied = await clipboard.copy(latest.current.query, ids, host.init.document.path)
    if (!copied) toast('error', latest.current.t('copyFailed'))
    return copied
  }
  /** Whether something among `ids`, or inside them, is locked: Cut and Delete do not apply (the canvas menu has them off). */
  const lockedIn = (ids: readonly string[]) => ids.some((id) => sync.view.withDescendants(id).some((inside) => sync.view.elements.get(inside)?.locked))
  /** Cut: nothing at all (no copy, the selection kept) when something in it is locked. */
  const cutIds = (ids: readonly string[]) => {
    if (lockedIn(ids)) return
    // What a paste would refuse is not taken away.
    if (new Set(ids.flatMap((id) => sync.view.withDescendants(id))).size > clipboard.PASTE_LIMIT) {
      toast('error', latest.current.t('cutTooMany'), latest.current.t('cutTooManyHint'))
      return
    }
    const key = boardScope(sync.view, page, 'edit.delete', { ids })
    void withObjectLease(host, key, async () => {
      if (await copyIds(ids)) await commit('edit.delete', { ids: [...ids] })
    })
  }
  /**
   * Pastes the board payload `from` holds (or the copy kept here) with its top-left at `at`; selects
   * the copies. A picture travels as its asset reference, so a picture copied on another board of
   * the workspace shows here too.
   */
  const pasteBoard = async (from: clipboard.Carried | null, at: Point) => {
    const board = host.init.document.path
    const found = await clipboard.payloadFor(from, board)
    if (!found || latest.current.readOnly) return
    const t = latest.current.t
    // A board's card on that board itself is what `card.add` refuses: the rest is pasted.
    const payload = clipboard.withoutBoard(found, board)
    if (payload.elements.length < found.elements.length) toast('error', t('pasteOwnCard'))
    if (!payload.elements.length) return
    const place = clipboard.pastePlace(at)
    const answer = await commit('edit.paste', { ...onPage(), payload, at: [place.x, place.y] }, undefined, (reason) => toast('error', t('pasteFailed'), reason))
    selectMade(createdOf(answer))
  }
  /**
   * One image.insert per picture, centred on `at` and each further one 24 units on; selects them.
   * Each is kept in the host's asset store first; a host that keeps none refuses them all, with one
   * notice.
   */
  const placePictures = async (files: File[], at: Point, named: boolean) => {
    const made: string[] = []
    for (const [index, file] of files.entries()) {
      const mime = clipboard.pictureMime(file)
      if (!mime) continue
      try {
        const bytes = new Uint8Array(await file.arrayBuffer())
        const centre = { x: at.x + index * clipboard.PICTURE_STEP, y: at.y + index * clipboard.PICTURE_STEP }
        const params = await clipboard.pictureParams(latest.current.keepPicture, bytes, mime, file.name, named ? file.name : '', centre)
        const answer = await latest.current.run('image.insert', { ...onPage(), ...params })
        made.push(...createdOf(answer ? (JSON.parse(answer) as Record<string, unknown>) : null))
      } catch (error) {
        const t = latest.current.t
        if (error instanceof PicturesUnavailable) {
          toast('error', t('picturesUnavailable'), t('picturesUnavailableHint'))
          break
        }
        // Too large, or not a picture after all: the reason, as the picture tool shows it.
        toast('error', t('pictureFailed'), errorText(error))
      }
    }
    if (!made.length) return
    await sync.pull(made)
    latest.current.onSelection(made)
  }
  /** A paste's content: pictures win over board text; `at` is where the key was pressed (else the pointer). */
  const pasteContent = (from: clipboard.Carried, at: Point | null) => {
    if (latest.current.readOnly) return
    const place = at ?? pointerWorld()
    if (from.files.length) void placePictures(from.files, place, false)
    else void pasteBoard(from, place)
  }
  clip.current = {
    paste: pasteContent,
    drop: (files, clientX, clientY) => {
      if (latest.current.readOnly) return
      const pictures = files.filter((file) => clipboard.pictureMime(file) != null)
      const others = files.filter((file) => clipboard.pictureMime(file) == null)
      if (others.length) toast('warning', latest.current.t('dropUnsupported'), others.map((file) => file.name).join(', '))
      if (pictures.length) void placePictures(pictures, toWorld(clientX, clientY), true)
    },
  }

  // The browser's paste, and pictures dropped from outside. A paste event (Cmd/Ctrl+V on the focused
  // canvas, or the host's Edit menu) carries the system clipboard without asking for permission;
  // where a browser sends none, the key's own fallback pastes the copy kept here.
  useEffect(() => {
    const box = container.current
    if (!box) return undefined
    const onPaste = (event: ClipboardEvent) => {
      if (latest.current.readOnly || editingNow.current || typingIn(event.target)) return
      const from = clipboard.carried(event.clipboardData)
      const key = pasteKey.current
      pasteKey.current = null
      event.preventDefault()
      if (key?.handled) return
      if (key) key.handled = true
      clip.current.paste(from, key?.at ?? null)
    }
    // Files dragged over the canvas are always taken, so the browser never opens a dropped file in
    // the editor's frame (its default for a drop nobody takes); a read-only board takes none of them.
    const carriesFiles = (event: DragEvent) => Array.from(event.dataTransfer?.types ?? []).includes('Files') || (event.dataTransfer?.files.length ?? 0) > 0
    const onDragOver = (event: DragEvent) => {
      if (!carriesFiles(event)) return
      event.preventDefault()
      if (event.dataTransfer) event.dataTransfer.dropEffect = latest.current.readOnly ? 'none' : 'copy'
    }
    const onDrop = (event: DragEvent) => {
      if (!carriesFiles(event)) return
      event.preventDefault()
      if (latest.current.readOnly) return
      // Pictures are placed; any other file gets a notice (clip.current.drop).
      clip.current.drop(Array.from(event.dataTransfer?.files ?? []), event.clientX, event.clientY)
    }
    // The browser never starts a selection or a drag of its own on what the canvas draws (WebKit
    // would extend a selection into the engine's SVG text and then drag it, swallowing the pointer);
    // the text box and the fields beside it keep theirs.
    const own = (event: Event) => {
      if (!typingIn(event.target)) event.preventDefault()
    }
    box.addEventListener('paste', onPaste)
    box.addEventListener('dragover', onDragOver)
    box.addEventListener('drop', onDrop)
    box.addEventListener('selectstart', own)
    box.addEventListener('dragstart', own)
    return () => {
      box.removeEventListener('paste', onPaste)
      box.removeEventListener('dragover', onDragOver)
      box.removeEventListener('drop', onDrop)
      box.removeEventListener('selectstart', own)
      box.removeEventListener('dragstart', own)
    }
  }, [])

  /** Cmd/Ctrl+V: the browser's paste event follows the key (and carries pictures); without one, the copy kept here. */
  const pasteFromKey = () => {
    const key = { at: pointerWorld(), handled: false }
    pasteKey.current = key
    window.setTimeout(() => {
      if (key.handled) return
      key.handled = true
      void pasteBoard(null, key.at)
      // A paste event later than this is the same key's: it is dropped, then the key is forgotten.
      window.setTimeout(() => {
        if (pasteKey.current === key) pasteKey.current = null
      }, 1000)
    }, 50)
  }

  const selectAll = () => {
    const pageView = sync.view.page(layerRef.current?.pageId ?? sync.view.pages[0]?.id)
    latest.current.onSelection([...new Set((pageView?.elements ?? []).map((id) => sync.view.selectable(id)))])
  }
  const duplicateIds = (ids: readonly string[], offset?: Point, done?: () => void) => {
    void commit('edit.duplicate', { ids: [...ids], ...(offset ? { offset: [offset.x, offset.y] } : {}) }, done).then((answer) => selectMade(createdOf(answer)))
  }
  /**
   * Deletes `ids` in one edit.delete (one undo step). A mind-map node goes with everything below
   * it and the branches into and below it; a lone node's parent is selected after.
   */
  const deleteIds = (ids: readonly string[]) => {
    const doomed = withSubtrees(sync.view, ids)
    if (lockedIn(doomed)) return
    const lone = ids.length === 1 && isMindNode(sync.view.elements.get(ids[0])) ? graphOf(sync.view, ids[0]) : null
    const parent = lone ? (lone.map.parent.get(ids[0]) ?? null) : null
    void commit('edit.delete', { ids: doomed }).then((answer) => {
      if (answer && parent && sync.view.elements.has(parent)) latest.current.onSelection([parent])
    })
  }
  const groupIds = (ids: readonly string[]) => {
    void commit('arrange.group', { ids: [...ids] }).then((answer) => {
      if (typeof answer?.id === 'string') latest.current.onSelection([answer.id])
    })
  }
  /** The groups among `ids` taken apart; their members stay selected with the rest (as a new group is). */
  const ungroupIds = (ids: readonly string[]) => {
    const groups = ids.filter((id) => sync.view.elements.get(id)?.kind === 'group')
    if (!groups.length) return
    const others = ids.filter((id) => !groups.includes(id))
    void commit('arrange.ungroup', { ids: groups }).then((answer) => {
      const members = Array.isArray(answer?.ids) ? answer.ids.filter((id): id is string => typeof id === 'string') : []
      if (members.length) latest.current.onSelection([...others, ...members].filter((id) => sync.view.elements.has(id)))
    })
  }

  // The menus' rows on the selection (Cut, Copy, Paste, Select all, Duplicate, Delete, Group,
  // Ungroup): the keys' own code, on the selection of now. A read-only board copies and selects
  // only, as its keys do.
  editRows.current = {
    cut: () => {
      const ids = latest.current.selection
      if (ids.length && !latest.current.readOnly) cutIds(ids)
    },
    copy: () => {
      const ids = latest.current.selection
      if (ids.length) void copyIds(ids)
    },
    paste: () => {
      if (latest.current.readOnly) return
      const v = viewport.current
      const middle = { x: v.x + v.width / v.zoom / 2, y: v.y + v.height / v.zoom / 2 }
      void clipboard.systemText().then((from) => pasteBoard(from, middle))
    },
    selectAll,
    duplicate: () => {
      const ids = latest.current.selection
      if (ids.length && !latest.current.readOnly) duplicateIds(ids)
    },
    remove: () => {
      const ids = latest.current.selection
      if (ids.length && !latest.current.readOnly) deleteIds(ids)
    },
    group: () => {
      const ids = latest.current.selection
      if (ids.length > 1 && !latest.current.readOnly) groupIds(ids)
    },
    ungroup: () => {
      const ids = latest.current.selection
      if (ids.length && !latest.current.readOnly) ungroupIds(ids)
    },
  }
  /**
   * A library cell dragged over the page: over the canvas its default box is previewed
   * centred on the pointer; let go there, one `element.add` makes that shape there (in the frame
   * under it), selected; let go elsewhere, nothing.
   */
  const libraryDrag = ({ shape, clientX, clientY, phase }: ShapeDrag) => {
    const box = container.current?.getBoundingClientRect()
    const inside = box != null && clientX >= box.left && clientX <= box.right && clientY >= box.top && clientY <= box.bottom
    const over = inside && container.current?.contains(document.elementFromPoint(clientX, clientY)) === true
    if (phase === 'cancel' || !over || latest.current.readOnly || editingNow.current) {
      setDraft(null)
      return
    }
    const made = clickBox('shape', toWorld(clientX, clientY))
    if (phase === 'move') {
      setDraft({ type: 'rect', box: made, dashed: true })
      return
    }
    setDraft(null)
    const element: Record<string, unknown> = { kind: 'shape', shapeKind: shape, frame: { x: made.x0, y: made.y0, width: made.x1 - made.x0, height: made.y1 - made.y0 }, ...styleParams(styleFor('shape', latest.current.drawStyle)) }
    const parent = frameUnder(center(made))
    if (parent) element.parent = parent
    container.current?.focus({ preventScroll: true })
    void commit('element.add', { elements: [element] }).then((answer) => {
      const created = createdOf(answer)
      if (created.length) latest.current.onSelection(created)
    })
  }

  /** A row of the canvas menu, on the elements the menu opened on. */
  const onMenu = (action: CanvasAction) => {
    const open = menu
    setMenu(null)
    if (!open) return
    const ids = open.ids ?? []
    switch (action) {
      case 'copy':
        void copyIds(ids)
        break
      case 'cut':
        cutIds(ids)
        break
      case 'paste':
        void clipboard.systemText().then((from) => pasteBoard(from, open.world))
        break
      case 'duplicate':
        duplicateIds(ids)
        break
      case 'front':
      case 'forward':
      case 'backward':
      case 'back':
        void commit(ORDER_COMMAND[action], { ids })
        break
      case 'group':
        groupIds(ids)
        break
      case 'ungroup':
        ungroupIds(ids)
        break
      case 'lock':
      case 'unlock':
        void commit('element.lock', { ids, locked: action === 'lock' })
        break
      case 'delete':
        deleteIds(ids)
        break
      case 'select-all':
        selectAll()
        break
      case 'comment':
        props.onComment(open.ids ? null : open.world)
        break
    }
  }

  const onContextMenu = (event: React.MouseEvent<SVGSVGElement>) => {
    event.preventDefault()
    if (editing || active.current) return
    const at = { x: event.clientX, y: event.clientY }
    const world = toWorld(event.clientX, event.clientY)
    const hit = hitAt(event.clientX, event.clientY, true)
    if (hit) {
      // A right-click on an element outside the selection selects it first (a locked one too).
      const id = selectableIn(hit)
      const ids = selection.includes(id) ? [...selection] : [id]
      if (!selection.includes(id)) onSelection(ids)
      setMenu({ at, world, ids })
    } else if (!readOnly || props.canComment) setMenu({ at, world, ids: null })
  }

  // The gestures' view of the canvas (gestures/types.ts): reads go through refs, so one object serves every render.
  const openTextRef = useRef(openText)
  openTextRef.current = openText
  const openNewTextRef = useRef(openNewText)
  openNewTextRef.current = openNewText
  const ctx = useMemo<GestureContext>(
    () => ({
      sync,
      coordinated: host.init.capabilities.includes('lease'),
      hold: async (ids, edit) => (await withObjectLease(host, boardScope(sync.view, latest.current.page, 'element.move', { ids }), edit)).granted,
      layer: () => layerRef.current,
      view: () => viewport.current,
      applyView,
      readOnly: () => latest.current.readOnly,
      selection: () => latest.current.selection,
      select: (ids) => latest.current.onSelection(ids),
      selectable: (id) => selectableRef.current(id),
      toolDone: () => {
        if (!latest.current.toolLock) latest.current.onTool('select')
      },
      shapeKind: () => latest.current.shapeKind,
      drawStyle: () => latest.current.drawStyle,
      highlightStyle: () => latest.current.highlightStyle,
      strokeLook: (style) => {
        const opacity = Number(style.opacity ?? 1)
        return {
          color: strokeCss(String(style.strokeColor ?? 'ink'), textDefaults.current.palette),
          width: strokeWidth(style.strokeSize),
          opacity: Number.isFinite(opacity) ? Math.min(1, Math.max(0.05, opacity)) : 1,
        }
      },
      t: () => latest.current.t,
      setDraft,
      setGuides,
      setDrops: (frames) => setDrops((now) => (now.length === frames.length && now.every((id, at) => id === frames[at]) ? now : frames)),
      // The overlay is drawn in the same frame as the fragments the gesture moved (the layer places them at once).
      setPreview: (next) => flushSync(() => setPreview(next)),
      setOverrides: (overrides) => layerRef.current?.setOverrides(overrides),
      setHidden: (ids) => layerRef.current?.setHidden(ids),
      setFaded: (ids) => layerRef.current?.setFaded(ids),
      setRaised: (ids) => layerRef.current?.setRaised(ids),
      setMindDrop: (drop) => setMindDropState((now) => (JSON.stringify(now) === JSON.stringify(drop) ? now : drop)),
      clearPreview,
      commit: (command, params, done, refused) => commitRef.current(command, params, done, refused),
      duplicate: (ids, by, done) => duplicateRef.current(ids, by, done),
      openText: (id, at) => openTextRef.current(id, at),
      openNewText: (x, y, width) => openNewTextRef.current(x, y, width),
      textLineHeight: () => Number(styleFor('text', latest.current.drawStyle).fontSize ?? textDefaults.current.fontSize) * textDefaults.current.ratio,
      selectionBox: (ids) => selectionBox(sync, layerRef.current, ids),
      frameUnder: (p) => frameUnderRef.current(p),
      elementUnder: (clientX, clientY, excluding) => elementUnderRef.current(clientX, clientY, excluding),
      elementsAt: (clientX, clientY) => {
        const out: string[] = []
        for (const node of document.elementsFromPoint(clientX, clientY)) {
          const id = elementAtRef.current(node)
          if (id && !out.includes(id)) out.push(id)
        }
        return out
      },
      endAt: (p, input, excluding) => endAtRef.current(p, input, excluding),
      setConnectHint,
      routeQuery: (answer) => sync.routeQuery(answer),
    }),
    [applyView, clearPreview, host, setConnectHint, sync],
  )
  const ctxRef = useRef(ctx)
  ctxRef.current = ctx
  const duplicateRef = useRef(duplicateIds)
  duplicateRef.current = duplicateIds
  const frameUnderRef = useRef(frameUnder)
  frameUnderRef.current = frameUnder
  const elementUnderRef = useRef(elementUnder)
  elementUnderRef.current = elementUnder
  const elementAtRef = useRef(elementAt)
  elementAtRef.current = elementAt
  const endAtRef = useRef(endAt)
  endAtRef.current = endAt
  const selectableRef = useRef(selectableIn)
  selectableRef.current = selectableIn

  /** The pointer's speed (screen pixels per millisecond) from the last sample to this event (by the browser's event times). */
  const speedOf = (event: React.PointerEvent<SVGSVGElement>): number => {
    const last = sample.current
    const now = { x: event.clientX, y: event.clientY, t: event.timeStamp }
    const dt = last ? now.t - last.t : 0
    const speed = last && dt > 0 ? distance(last, now) / dt : (last?.speed ?? 0)
    sample.current = { ...now, speed }
    return speed
  }

  const inputOf = (event: React.PointerEvent<SVGSVGElement>, speed = 0): PointerInput => ({
    p: toWorld(event.clientX, event.clientY),
    clientX: event.clientX,
    clientY: event.clientY,
    shift: event.shiftKey,
    alt: event.altKey,
    command: event.metaKey || event.ctrlKey,
    speed,
    native: event.nativeEvent,
  })

  /**
   * Edge scrolling: the view scrolls while a move, marquee or resize holds the pointer at
   * the canvas's edge, and the gesture follows the board point now under the resting pointer
   * (without snapping while the board slides under it).
   */
  const edge = useMemo(
    () =>
      new EdgeScroller((dx, dy) => {
        const v = viewport.current
        applyView({ x: v.x + dx / v.zoom, y: v.y + dy / v.zoom })
        const now = active.current
        const last = lastInput.current
        if (!now?.dragging || !last) return
        const moved: PointerInput = { ...last, p: toWorld(last.clientX, last.clientY), speed: Infinity }
        lastInput.current = moved
        now.gesture.move(ctxRef.current, moved)
      }),
    [applyView, toWorld],
  )
  useEffect(() => () => edge.stop(), [edge])
  edgeRef.current = edge

  /** Lets the gesture's pointer go and forgets the gesture. */
  const release = () => {
    const now = active.current
    active.current = null
    now?.dropLease?.()
    edge.stop()
    lastInput.current = null
    gestureCursorNow.current = null
    setGestureCursor(null)
    setDragActive(false)
    if (now && now.svg.hasPointerCapture?.(now.pointerId)) now.svg.releasePointerCapture(now.pointerId)
  }

  /** The arrow-key nudges under way land as one element.move (one undo step). */
  const endNudge = () => {
    if (nudgeTimer.current != null) window.clearTimeout(nudgeTimer.current)
    nudgeTimer.current = null
    const run = nudge.current
    nudge.current = null
    run?.end(ctx)
  }
  const endNudgeRef = useRef(endNudge)
  endNudgeRef.current = endNudge

  /** Escape, or the browser taking the pointer: the gesture puts back what it changed, the preview goes, the pointer is let go. */
  const cancelGesture = () => {
    const now = active.current
    if (!now) return false
    note(`cancel ${now.gesture.type}`)
    release()
    now.gesture.cancel(ctx)
    clearPreview()
    return true
  }

  /** The press: picks the gesture (the handle under it, else the tool and what it hit) and holds it. */
  const startGesture = (event: React.PointerEvent<SVGSVGElement>, input: PointerInput): Gesture | null => {
    const v = sync.view
    if (event.button === 1 || tool === 'hand' || space.current) {
      // A Space held for a pan does not fold a branch when it is let go.
      spaceTap.current = false
      return downPan(ctx, input)
    }
    if (event.button !== 0) return null
    const handle = (event.target as Element).closest?.('[data-handle]')?.getAttribute('data-handle') ?? null
    if (handle && !readOnly) {
      const [kind, value] = handle.split(':')
      if (kind === 'resize') {
        const element = selection.length === 1 ? v.elements.get(selection[0]) : null
        const box = element && isBoxed(element.kind) ? v.rect(element) : null
        if (element && box) {
          // A text's side handle sets its width; it keeps its stored height (one line when it had none).
          const side = element.kind === 'text' && (value === 'east' || value === 'west')
          const line = sync.fragments.full.get(element.id)?.text?.lineHeight ?? box.y1 - box.y0
          return downResize(ctx, element.id, value as Handle, box, element.rotation, side ? { height: element.size?.h ?? line } : undefined)
        }
        // A selection (or a stroke or group) scales as a whole, by the bounds the engine maps from.
        const roots = selection.filter((id) => v.elements.has(id))
        const bounds = roots.reduce<Rect | null>((all, id) => {
          const element = v.elements.get(id)
          return element ? union(all, v.bounds(element)) : all
        }, null)
        return roots.length && bounds ? downScale(ctx, roots, [...new Set(roots.flatMap((id) => v.withDescendants(id)))], value as Handle, bounds) : null
      }
      if (kind === 'rotate') {
        const box = selectionBox(sync, layerRef.current, selection)
        return box ? downRotate(ctx, input, [...selection], center(box)) : null
      }
      if (kind === 'terminal') return selection[0] ? downTerminal(ctx, input, selection[0], value as 'start' | 'end') : null
      // A selected shape's connection handle, or a side midpoint the select tool shows near a shape's edge.
      if (kind === 'connect' || kind === 'point') {
        const element = v.elements.get(kind === 'connect' ? selection[0] : (connectHintNow.current?.element ?? ''))
        const box = element ? v.rect(element) : null
        const side = CONNECTION_HANDLES.find((item) => item.side === value)
        if (!element || !box || !side) return null
        return downConnect(ctx, { element: element.id, anchor: side.anchor, point: v.boundPoint(element, box, side.anchor), side: side.side }, input.p, kind === 'point')
      }
      if (kind === 'bend' || kind === 'waypoint') {
        const connector = selection.length === 1 ? v.elements.get(selection[0]) : null
        const route = connector ? selectedRoutes.get(connector.id) : null
        const at = Number(value)
        if (!connector || !route || !Number.isInteger(at)) return null
        const elbow = connector.connectorKind === 'elbow'
        // An elbow's bends are its corners: they are removed (double-click) but not dragged one by one.
        if (kind === 'waypoint' && elbow) return null
        const bend: BendHandle = kind === 'waypoint' ? { kind: 'move', waypoint: at } : { kind: elbow ? 'shift' : 'insert', segment: at }
        return downBend(ctx, input, connector.id, bend, route.points)
      }
    }
    if (tool === 'select') {
      const hit = hitAt(event.clientX, event.clientY)
      // A drilled-into group is left by a press outside it.
      if (focusGroup.current && !(hit && within(hit, focusGroup.current))) focusGroup.current = null
      if (hit) {
        // A mind-map node (not a root) is dragged to another place in its map; with
        // Shift, Cmd or Ctrl, or within a selection of several, it moves as any element does.
        const target = selectableIn(hit)
        const additive = input.shift || input.command
        const inSeveral = selection.includes(target) && selection.length > 1
        const node = !readOnly && target === hit && !additive && !inSeveral && isMindNode(sync.view.elements.get(target)) ? downMindMove(ctx, input, target) : null
        return node ?? downMove(ctx, input, hit)
      }
      // Locked elements are the empty canvas for a press; a click on one still selects it.
      const locked = hitAt(event.clientX, event.clientY, true)
      return downBrush(ctx, input, locked && sync.view.elements.get(locked)?.locked ? selectableIn(locked) : null)
    }
    if (readOnly) return null
    if (tool === 'text') return downText(ctx, input, elementAt(event.target))
    if (tool === 'mindmap') {
      placeMindMap(ctx, input.p)
      return null
    }
    if (tool === 'connector') return downConnect(ctx, endAt(input.p, input, []), input.p)
    if (tool === 'pen' || tool === 'highlight') return downPen(ctx, input, tool === 'highlight')
    if (tool === 'eraser') return downErase(ctx, input)
    return downDraw(ctx, input, tool)
  }

  useEffect(() => () => {
    nudge.current?.cancel()
    active.current?.gesture.cancel(ctxRef.current)
    active.current?.dropLease?.()
    active.current = null
  }, [])

  const onPointerDown = (event: React.PointerEvent<SVGSVGElement>) => {
    placeEraser(event.clientX, event.clientY)
    note(`down ${tool}${editing ? ' editing' : ''} ${event.button}`)
    pointer.current = { x: event.clientX, y: event.clientY }
    // A press on the canvas closes the text box, committing it (whatever has the focus).
    if (editing) {
      // A box that could not be shown (its element has no text frame) just closes.
      if (commitEditor.current) commitEditor.current()
      else setEditing(null)
      return
    }
    // The canvas takes the keys (tool letters, Delete, Undo) once it is used, and no selection of the
    // page's text is left for the browser to extend or drag.
    container.current?.focus({ preventScroll: true })
    const selected = window.getSelection()
    if (selected && selected.rangeCount) selected.removeAllRanges()
    afterEdit.current = null
    // A press while another is held (a second button) ends the first.
    if (active.current) cancelGesture()
    endNudge()
    setHover(null)
    sample.current = { x: event.clientX, y: event.clientY, t: event.timeStamp, speed: 0 }
    const gesture = startGesture(event, inputOf(event))
    setConnectHint(null)
    if (!gesture) return
    const svg = event.currentTarget
    svg.setPointerCapture?.(event.pointerId)
    active.current = { gesture, pointerId: event.pointerId, start: { x: event.clientX, y: event.clientY }, dragging: !gesture.threshold, svg, before: selection }
    if (!gesture.threshold) {
      showGestureCursor(gesture.cursor)
      setDragActive(true)
    }
  }

  /** The element the pointer is over, for the hover outline (select tool, no gesture): what a press there would select. */
  const hoverAt = (clientX: number, clientY: number): string | null => {
    if (tool !== 'select' || editing) return null
    const hit = hitAt(clientX, clientY)
    return hit ? selectableIn(hit) : null
  }

  /** The eraser's round cursor follows the pointer (set on the node, no render). */
  const placeEraser = (clientX: number, clientY: number) => {
    const ring = eraserRing.current
    if (!ring) return
    const p = toWorld(clientX, clientY)
    ring.setAttribute('cx', String(p.x))
    ring.setAttribute('cy', String(p.y))
    ring.setAttribute('visibility', 'visible')
  }

  const placeEraserRef = useRef(placeEraser)
  placeEraserRef.current = placeEraser

  /** Ends the gesture under way as its release would, at `input`. */
  const finishGesture = (input: PointerInput) => {
    const now = active.current
    if (!now) return
    note(`finish ${now.gesture.type}`)
    if (now.waiting) { now.finishAt = input; return }
    now.gesture.up(ctx, input, now.dragging)
    release()
  }

  const onPointerMove = (event: React.PointerEvent<SVGSVGElement>) => {
    pointer.current = { x: event.clientX, y: event.clientY }
    placeEraser(event.clientX, event.clientY)
    const now = active.current
    const speed = speedOf(event)
    // The mouse button was let go where the canvas did not hear it: the gesture ends there, so it
    // never lives on into the next press.
    if (now && now.pointerId === event.pointerId && event.pointerType === 'mouse' && event.buttons === 0) {
      finishGesture(lastInput.current ?? inputOf(event, speed))
      return
    }
    if (!now || now.pointerId !== event.pointerId) {
      const over = hoverAt(event.clientX, event.clientY)
      if (over !== hoverNow.current) setHover(over)
      // The connector tool shows where an end would go; the select tool a shape's side midpoints near its edge.
      const p = toWorld(event.clientX, event.clientY)
      if (editing || readOnly) setConnectHint(null)
      else if (tool === 'connector') setConnectHint(targetHint(endAt(p, event, [])))
      // Over a handle (a selected connector's end on a shape's midpoint, say) the handle is what a press takes.
      else if (tool === 'select') setConnectHint((event.target as Element).closest?.('[data-handle]:not([data-handle^="point:"])') ? null : pointsNear(p, (() => {
            const id = elementAt(event.target)
            return id && sync.view.elements.get(id)?.kind === 'shape' ? id : null
          })()))
      else setConnectHint(null)
      return
    }
    if (!now.dragging) {
      if (distance(now.start, { x: event.clientX, y: event.clientY }) < DRAG_THRESHOLD) return
      now.dragging = true
      const ids = now.gesture.leaseIds
      const key = ids && host.init.capabilities.includes('lease') && boardScope(sync.view, page, 'element.move', { ids })
      if (key) {
        now.waiting = true
        void withObjectLease(host, key, async () => {
          if (active.current !== now) return
          now.waiting = false
          const held = new Promise<void>(resolve => { now.dropLease = resolve })
          if (lastInput.current) now.gesture.move(ctx, lastInput.current)
          setDragActive(true)
          if (now.finishAt) finishGesture(now.finishAt)
          await held
        }).then(outcome => {
          if (!outcome.granted && active.current === now) {
            cancelGesture()
            latest.current.onSelection(now.before.filter(id => sync.view.elements.has(id)))
          }
        })
      } else setDragActive(true)
    }
    const input = inputOf(event, speed)
    lastInput.current = input
    if (now.waiting) return
    now.gesture.move(ctx, input)
    // A resize that flipped over its opposite side turns its cursor, in the same step as the box.
    showGestureCursor(now.gesture.cursor)
    const box = container.current?.getBoundingClientRect()
    if (now.gesture.edgeScroll && box) edge.update({ x: event.clientX, y: event.clientY }, box)
  }

  const onPointerUp = (event: React.PointerEvent<SVGSVGElement>) => {
    const now = active.current
    note(`${event.type} ${now?.gesture.type ?? 'none'}`)
    if (!now || now.pointerId !== event.pointerId) return
    finishGesture(inputOf(event))
  }

  const onDoubleClick = (event: React.MouseEvent<SVGSVGElement>) => {
    // A double-click on a selected connector's bend removes it (an elbow's: all of them, back to its own route).
    const bend = document
      .elementsFromPoint(event.clientX, event.clientY)
      .map((node) => node.getAttribute('data-handle'))
      .find((handle) => handle?.startsWith('waypoint:'))
    const connector = bend && selection.length === 1 ? sync.view.elements.get(selection[0]) : null
    if (bend && connector?.kind === 'connector' && !readOnly) {
      const at = Number(bend.split(':')[1])
      const kept = connector.connectorKind === 'elbow' ? [] : connector.waypoints.filter((_, index) => index !== at)
      void commit('connector.setWaypoints', { id: connector.id, waypoints: kept.map((p) => [p.x, p.y]) })
      return
    }
    // A captured pointer's clicks target the canvas: find what is under it.
    const hit = tool === 'select' ? hitAt(event.clientX, event.clientY) : elementUnder(event.clientX, event.clientY, null)
    if (hit && tool !== 'select') {
      openText(hit)
      return
    }
    if (hit) {
      const target = selectableIn(hit)
      // On a group, a double-click goes one level down and selects the member there; on
      // that member, the next one opens its text.
      if (sync.view.elements.get(target)?.kind === 'group') {
        focusGroup.current = target
        onSelection([selectableIn(hit)])
        return
      }
      openText(target)
      return
    }
    // A locked element is not written into, and no text is made over it.
    if (tool === 'select' && hitAt(event.clientX, event.clientY, true)) return
    // On the empty canvas, a new text there.
    if (tool === 'select' && !readOnly) openText(null, toWorld(event.clientX, event.clientY))
  }

  const onWheel = useCallback(
    (event: WheelEvent) => {
      event.preventDefault()
      const box = container.current?.getBoundingClientRect()
      if (event.ctrlKey || event.metaKey) {
        // At most 10% per event, however large its delta (a mouse notch, a trackpad pinch).
        const unit = event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? 100 : 1
        const step = Math.max(-WHEEL_ZOOM_STEP, Math.min(WHEEL_ZOOM_STEP, (event.deltaY * unit) / 100))
        zoomAt(step < 0 ? 1 - step : 1 / (1 + step), { x: event.clientX - (box?.left ?? 0), y: event.clientY - (box?.top ?? 0) })
      } else {
        const v = viewport.current
        applyView({ x: v.x + event.deltaX / v.zoom, y: v.y + event.deltaY / v.zoom })
      }
      placeEraserRef.current(event.clientX, event.clientY)
    },
    [applyView, zoomAt],
  )

  useEffect(() => {
    const box = container.current
    if (!box) return undefined
    box.addEventListener('wheel', onWheel, { passive: false })
    return () => box.removeEventListener('wheel', onWheel)
  }, [onWheel])

  /**
   * Where something new of `size` goes (a diagram from text must not cover what is there):
   * the middle of the view when nothing is there, else the nearest place on a grid of half its size
   * around it whose box, with `FREE_GAP` round it, meets nothing on the page.
   */
  const freeSpot = (size: { w: number; h: number }): Point => {
    const v = viewport.current
    const middle = { x: v.x + v.width / v.zoom / 2, y: v.y + v.height / v.zoom / 2 }
    const layer = layerRef.current
    if (!layer) return middle
    const step = { x: (size.w + FREE_GAP) / 2, y: (size.h + FREE_GAP) / 2 }
    const spots: Point[] = []
    for (let i = -FREE_RINGS; i <= FREE_RINGS; i += 1) for (let j = -FREE_RINGS; j <= FREE_RINGS; j += 1) spots.push({ x: middle.x + i * step.x, y: middle.y + j * step.y })
    spots.sort((a, b) => distance(a, middle) - distance(b, middle))
    const free = spots.find((c) => layer.query(grow({ x0: c.x - size.w / 2, y0: c.y - size.h / 2, x1: c.x + size.w / 2, y1: c.y + size.h / 2 }, FREE_GAP)).length === 0)
    if (free) return free
    // Nothing free near the view: right of everything on the page.
    const all = contentBox()
    return all ? { x: all.x1 + FREE_GAP + size.w / 2, y: all.y0 + size.h / 2 } : middle
  }

  const reveal = (area: Rect) => {
    const v = viewport.current
    if (!v.width || !v.height) return
    const seen = { x0: v.x, y0: v.y, x1: v.x + v.width / v.zoom, y1: v.y + v.height / v.zoom }
    if (area.x0 >= seen.x0 && area.y0 >= seen.y0 && area.x1 <= seen.x1 && area.y1 <= seen.y1) return
    // At this zoom, or the most that shows it whole (never closer than now).
    show(area, v.zoom)
  }

  /** Shift+2: the selection at 100%, centred; already at 100%, the selection fitted. */
  const showSelection = () => {
    const box = selectionBox(sync, layerRef.current, latest.current.selection)
    if (!box) return
    const v = viewport.current
    if (v.zoom !== 1) {
      const c = center(box)
      applyView({ zoom: 1, x: c.x - v.width / 2, y: c.y - v.height / 2 })
    } else show(box, MAX_ZOOM)
  }

  // The editor's keys (the frame runs the engine's own shortcuts, such as Undo).
  useImperativeHandle(
    props.api,
    () => ({
      grow: (node: string, sibling: boolean) => growMap(node, sibling),
      edit: (id: string) => openText(id),
      focus: () => container.current?.focus({ preventScroll: true }),
      textQuote: () => (editingNow.current?.id && quote.current?.id === editingNow.current.id && quote.current.text.trim() ? quote.current : null),
      element: () => container.current,
      libraryDrag: (drag: ShapeDrag) => libraryDrag(drag),
      freeSpot: (size) => freeSpot(size),
      reveal: (area) => reveal(area),
      cut: () => editRows.current?.cut(),
      copy: () => editRows.current?.copy(),
      paste: () => editRows.current?.paste(),
      selectAll: () => editRows.current?.selectAll(),
      duplicate: () => editRows.current?.duplicate(),
      remove: () => editRows.current?.remove(),
      group: () => editRows.current?.group(),
      ungroup: () => editRows.current?.ungroup(),
      keyDown: (event: KeyboardEvent) => {
        // A text box has the keys from the moment it shows. Escape and Enter that reach the canvas while
        // one is open (its element cannot show it, or the focus was moved here) still close it as they do
        // in it, and no other key does anything here.
        if (editing) {
          const inBox = (event.target as Element | null)?.closest?.('[data-testid="board-text-box"], [data-testid="board-text-marks"]')
          if (!inBox && !event.isComposing && (event.key === 'Escape' || (event.key === 'Enter' && !event.shiftKey))) {
            if (commitEditor.current) commitEditor.current()
            else setEditing(null)
            return true
          }
          return false
        }
        // The canvas menu's rows keep their keys (the arrows, Delete), and so do the selection bar's menus.
        if ((event.target as Element | null)?.closest?.('[data-testid="board-canvas-menu"], [data-testid="board-selection-bar"]')) return false
        const command = event.metaKey || event.ctrlKey
        const ids = latest.current.selection
        const key = event.key.toLowerCase()
        // Any other key lands the nudges under way first.
        if (nudge.current && !(event.key in ARROWS && !command)) endNudge()
        const clipboardKey = command && !event.altKey && !event.shiftKey
        // Copy works in a read-only board too; with nothing selected the key goes on.
        if (clipboardKey && key === 'c') {
          if (!ids.length) return false
          void copyIds(ids)
          return true
        }
        if (event.key === ' ' && !command) {
          if (!event.repeat && !space.current) spaceTap.current = true
          space.current = true
          setSpaceHeld(true)
          return true
        }
        // Escape cancels the gesture, else clears the selection, else returns to Select; with
        // nothing of these it is not taken and goes on to the frame (KitPointer 4.4).
        if (event.key === 'Escape') {
          // A selection bar menu open while the canvas holds the keys (the browser did not focus the
          // pressed button, as WebKit does not): this Escape closes the menu only (kit-editor's menu
          // closes on it), and the selection stays.
          if (document.querySelector('[data-testid="board-selection-bar"] [role="menu"]')) {
            if (ids.length === 1) afterEdit.current = ids[0]
            return true
          }
          if (cancelGesture()) return true
          // Inside a group drilled into, back up one level: the group is selected.
          const group = focusGroup.current
          if (group && latest.current.selection.length && sync.view.elements.has(group)) {
            const parent = sync.view.elements.get(group)?.parent
            focusGroup.current = parent && sync.view.elements.get(parent)?.kind === 'group' ? parent : null
            latest.current.onSelection([group])
            return true
          }
          if (latest.current.selection.length) latest.current.onSelection([])
          else if (latest.current.tool !== 'select') onTool('select')
          else return false
          return true
        }
        // The view: Shift+0 100%, Shift+1 everything, Shift+2 the selection.
        if (event.shiftKey && !command && !event.altKey && (event.code === 'Digit0' || event.code === 'Digit1' || event.code === 'Digit2')) {
          if (event.code === 'Digit0') zoomAt(1 / viewport.current.zoom)
          else if (event.code === 'Digit1') {
            const box = contentBox()
            if (box) show(box)
          } else showSelection()
          return true
        }
        if (command && key === 'a') {
          selectAll()
          return true
        }
        if (latest.current.readOnly) {
          if (event.key === '?') {
            shortcuts?.show()
            return true
          }
          return false
        }
        if (clipboardKey && key === 'x') {
          if (!ids.length) return false
          cutIds(ids)
          return true
        }
        // Not taken, so the browser's paste event follows (with what the system clipboard holds).
        if (clipboardKey && key === 'v') {
          pasteFromKey()
          return false
        }
        // These work on the selection; without one they do nothing (not the engine command's dialog).
        if (event.key === 'Delete' || event.key === 'Backspace') {
          if (!ids.length) return true
          deleteIds(ids)
          return true
        }
        if (command && key === 'd') {
          if (!ids.length) return true
          duplicateIds(ids)
          return true
        }
        if (command && key === 'g') {
          if (!ids.length) return true
          if (event.shiftKey) ungroupIds(ids)
          else if (ids.length > 1) groupIds(ids)
          return true
        }
        const plainKey = !command && !event.altKey && !event.shiftKey && !event.repeat
        const mindNode = ids.length === 1 && isMindNode(sync.view.elements.get(ids[0])) ? graphOf(sync.view, ids[0]) : null
        // Tab grows a branch from the selected node, Enter a sibling beside it (v1's keys).
        if (event.key === 'Tab' && plainKey && mindNode) {
          growMap(ids[0], false)
          return true
        }
        if (event.key === 'Enter' && plainKey && mindNode && mindNode.root !== ids[0]) {
          growMap(ids[0], true)
          return true
        }
        if (event.key === 'Enter' && ids.length === 1) {
          openText(ids[0])
          return true
        }
        const arrow = ARROWS[event.key]
        // In a mind map the arrows go from node to node: the parent, a child, a sibling.
        if (arrow && mindNode && !command && !event.altKey) {
          const next = walk(sync.view, mindNode, ids[0], event.key as ArrowKey)
          if (next) latest.current.onSelection([next])
          return true
        }
        if (arrow && ids.length && !command) {
          // A run of nudges (keys held, repeating) is previewed and lands as one element.move when
          // the last arrow is let go: one undo step.
          const step = event.shiftKey ? 10 : 1
          arrowsHeld.current.add(event.key)
          if (nudge.current && !nudge.current.same(ids)) endNudge()
          if (!nudge.current) nudge.current = new NudgeRun(ctx, ids)
          nudge.current.add(ctx, arrow.x * step, arrow.y * step)
          // Should the key's release never come (the focus went elsewhere), the run lands anyway.
          if (nudgeTimer.current != null) window.clearTimeout(nudgeTimer.current)
          nudgeTimer.current = window.setTimeout(() => endNudgeRef.current(), NUDGE_IDLE)
          return true
        }
        if (command || event.altKey) return false
        // A character typed with one element selected that takes text starts its text with it.
        if (latest.current.tool === 'select' && [...event.key].length === 1 && event.key !== ' ' && !event.isComposing && ids.length === 1 && ids[0] !== afterEdit.current && takesTyping(sync.view.elements.get(ids[0])) && sync.fragments.full.get(ids[0])?.text != null) {
          openText(ids[0], undefined, event.key)
          return true
        }
        if (event.key === '?') {
          shortcuts?.show()
          return true
        }
        // Q turns tool lock on or off (a tool letter like the others).
        if (event.key.toLowerCase() === LOCK_KEY) {
          latest.current.onToolLock()
          return true
        }
        const next = TOOL_KEYS[event.key.toLowerCase()]
        if (next) {
          onTool(next)
          return true
        }
        return false
      },
    }),
    [clearPreview, commit, editing, growMap, onSelection, onTool, openText, shortcuts, sync],
  )

  useEffect(() => {
    const up = (event: KeyboardEvent) => {
      if (event.key in ARROWS) {
        arrowsHeld.current.delete(event.key)
        if (!arrowsHeld.current.size) endNudgeRef.current()
        return
      }
      if (event.key !== ' ') return
      space.current = false
      setSpaceHeld(false)
      // Space pressed and let go without a pan folds or unfolds the selected mind-map branch.
      const tapped = spaceTap.current
      spaceTap.current = false
      if (tapped) foldRef.current()
    }
    // A Space released while the page had no focus never comes back as a keyup; nudges under way land.
    const lost = () => {
      spaceTap.current = false
      space.current = false
      setSpaceHeld(false)
      arrowsHeld.current.clear()
      endNudgeRef.current()
    }
    window.addEventListener('keyup', up)
    window.addEventListener('blur', lost)
    return () => {
      window.removeEventListener('keyup', up)
      window.removeEventListener('blur', lost)
    }
  }, [])

  // The overlay: hover, selection, handles, the gesture's draft, snap guides.
  void tick
  const view = sync.view
  const selected = selection.flatMap((id) => view.elements.get(id) ?? [])
  const selBox = selectionBox(sync, layerRef.current, selection)
  const px = 1 / zoom
  const single = selected.length === 1 ? selected[0] : null
  const singleBox = single ? view.rect(single) : null
  // A selection of several (or one group or stroke) shows one frame round it all, with the handles,
  // and a thin outline of each member in its own shape, not a box per element.
  const several = selected.length > 1 || single?.kind === 'group' || single?.kind === 'stroke'
  const memberOutline = (element: BoardElement, depth = 0): ReactElement[] => {
    const common = { className: 'board-member', strokeWidth: px, 'data-selected': element.id, 'data-testid': 'board-selection-member' }
    if (element.kind === 'group') return depth > 64 ? [] : view.children(element.id).flatMap((child) => memberOutline(child, depth + 1))
    if (element.kind === 'connector') {
      if (dragActive) return []
      const route = selectedRoutes.get(element.id)
      if (route?.path) return [<path key={element.id} {...common} d={route.path} />]
      return [<polyline key={element.id} {...common} points={view.route(element).map((q) => `${q.x},${q.y}`).join(' ')} />]
    }
    if (element.kind === 'stroke') return element.points.length > 1 ? [<polyline key={element.id} {...common} points={element.points.map((q) => `${q.x},${q.y}`).join(' ')} />] : []
    const box = view.rect(element)
    if (!box) return []
    const c = center(box)
    const turn = element.rotation ? `rotate(${element.rotation} ${c.x} ${c.y})` : undefined
    if (element.kind === 'shape') return [<path key={element.id} {...common} d={outlinePath(view.outlineOf(element), box)} transform={turn} />]
    return [<rect key={element.id} {...common} x={box.x0} y={box.y0} width={box.x1 - box.x0} height={box.y1 - box.y0} transform={turn} />]
  }
  // While a text box is open the selection is only outlined: no handles beside the box and its bar.
  const handlesShown = !readOnly && !editing
  const resizable = handlesShown && single && singleBox && !single.locked && isBoxed(single.kind)
  // A selection of several, or one stroke or group, scales by its bounds.
  const scalable = handlesShown && !resizable && selected.length > 0 && !selected.some((element) => element.locked) && !(single?.kind === 'connector')
  const scaleBox = scalable ? selected.reduce<Rect | null>((all, element) => union(all, view.bounds(element)), null) : null
  // A mind-map branch is its map's: it has no ends or bends to drag.
  const connector = handlesShown && single?.kind === 'connector' && !single.locked && !dragActive && !isBranch(view, single) ? view.route(single) : null
  // A selected connector's look: highlighted along its line, its two ends,
  // a point in the middle of each segment (an elbow's inner ones), and its bends. A middle point
  // that would sit on the connector's label slides along its segment to just past the label, or is
  // left out where the segment has no room beside it (it would cover the label).
  const connectorLook = (() => {
    if (!connector || !single) return null
    const route = selectedRoutes.get(single.id)
    if (!route) return null
    const elbow = single.connectorKind === 'elbow'
    const corners = route.points
    // The label's glyphs as drawn (in board units: a connector's fragment is in world coordinates), else its text frame.
    const glyphs = single.text ? textBox(single.id) : null
    const area = glyphs ?? (single.text ? (route.text?.area ?? null) : null)
    const label = area ? grow(area, LABEL_CLEAR / zoom) : null
    const middles = corners.slice(0, -1).flatMap((a, index) => {
      const b = corners[index + 1]
      const length = b ? distance(a, b) : 0
      if (!b || length * zoom < MIN_SEGMENT) return []
      if (elbow && (index === 0 || index === corners.length - 2 || (a.x !== b.x && a.y !== b.y))) return []
      const along = (t: number) => ({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t })
      let at = along(0.5)
      if (label && contains(label, at)) {
        const inside = segmentIn(a, b, label)
        // The handle keeps half a segment's minimum from either end.
        const room = MIN_SEGMENT / 2 / zoom / length
        const ways = inside ? [inside[1], inside[0]].filter((t) => t >= room && t <= 1 - room).sort((p, q) => Math.abs(p - 0.5) - Math.abs(q - 0.5)) : []
        if (!ways.length) return []
        at = along(ways[0])
      }
      return [{ index, at, cursor: elbow ? (a.y === b.y ? 'ns-resize' : 'ew-resize') : 'move' }]
    })
    return { route, middles, waypoints: single.waypoints, elbow }
  })()
  // While a gesture drags, the handles that start other gestures (connect, mind-map controls) wait.
  const dragging = gestureCursor != null || preview != null
  const connectable = handlesShown && single?.kind === 'shape' && singleBox && !single.locked && tool === 'select' && !dragging
  // A selected mind-map node's quick controls (v1's `WhiteboardMindMapQuickControls`).
  const mindGraph = useMemo(() => (single && isMindNode(single) && !single.locked ? graphOf(view, single.id) : null), [single, view, tick])
  const lanes = handlesShown && tool === 'select' && single && singleBox && mindGraph && !dragging ? controlLanes(view, mindGraph, single.id, singleBox, zoom) : []
  // The selection as the gesture previews it: moved, resized, scaled or turned with it.
  const shownSingle = preview?.type === 'resize' ? preview.box : singleBox
  const shownScale = preview?.type === 'scale' ? preview.box : scaleBox
  const selectionTransform = preview?.type === 'move' ? `translate(${preview.dx} ${preview.dy})` : preview?.type === 'rotate' ? `rotate(${preview.degrees} ${preview.origin.x} ${preview.origin.y})` : undefined
  const turned = preview?.type === 'rotate' ? preview.degrees : 0
  const shift = preview?.type === 'move' ? { x: preview.dx, y: preview.dy } : { x: 0, y: 0 }
  // The rotate handle: outside the selection's top-right corner, clear of the connection handle above the top edge.
  const rotateAt = (() => {
    if (!handlesShown || !selBox || !selected.some((element) => isBoxed(element.kind) && !element.locked)) return null
    if (resizable && single && shownSingle) {
      const corner = anchorPoint(shownSingle, single.rotation, [1, 0])
      const out = rotate({ x: 16 * px, y: -16 * px }, { x: 0, y: 0 }, single.rotation)
      return { x: corner.x + out.x, y: corner.y + out.y }
    }
    const box = shownScale ?? selBox
    return { x: box.x1 + 16 * px, y: box.y0 - 16 * px }
  })()
  const hovered = hover && tool === 'select' && !dragging && !selection.includes(hover) ? view.elements.get(hover) : undefined
  const hoverBox = hovered ? layerRef.current?.worldBox(hovered.id) ?? null : null
  const hoverMovable = hover != null && tool === 'select' && !readOnly && !view.elements.get(hover)?.locked
  const cursor = gestureCursor ?? (tool === 'hand' || spaceHeld ? 'grab' : tool === 'select' ? (hoverMovable ? 'move' : 'default') : tool === 'eraser' ? 'none' : 'crosshair')
  // What the tests read (`kitBoard.overlay()`): the selection's frame and the hover outline as drawn.
  const frameOf = (): OverlayInfo['selection'] => {
    if (single && resizable && shownSingle) {
      const box = single.rotation || preview?.type === 'resize' ? shownSingle : (layerRef.current?.worldBox(single.id) ?? shownSingle)
      return { box: offset(box, shift.x, shift.y), rotation: single.rotation + turned }
    }
    const box = shownScale ?? selBox
    return box ? { box: offset(box, shift.x, shift.y), rotation: turned } : null
  }
  overlayInfo.current = {
    selection: selected.length ? frameOf() : null,
    hover: hovered && hoverBox ? { id: hovered.id, box: hoverBox } : null,
    handles: resizable || shownScale ? HANDLES.length : 0,
  }
  // The selection bar: with the select tool, next to the selection, clear of its
  // handles; hidden while a gesture drags, while a text box or the canvas menu is open.
  // A person who may only comment gets the bar with New comment alone.
  const barShown = (!readOnly || props.canComment) && tool === 'select' && selected.length > 0 && selBox != null && !editing && !dragging && !dragActive && menu == null
  const barClear = connectable ? 30 : rotateAt ? 22 : connector ? 6 : 0
  /** What the bar should not cover: the other elements' boxes (not the selection, what it holds or what holds it) and the mind-map controls. */
  const barOthers = (area: Rect): Rect[] => {
    const layer = layerRef.current
    if (!layer || !selBox) return []
    const skip = new Set(selection.flatMap((id) => view.withDescendants(id)))
    const boxes = layer.query(area).flatMap((id) => {
      const element = view.elements.get(id)
      const box = element && !skip.has(id) && isBoxed(element.kind) ? layer.worldBox(id) : null
      if (!box) return []
      const holds = box.x0 <= selBox.x0 && box.y0 <= selBox.y0 && box.x1 >= selBox.x1 && box.y1 >= selBox.y1
      return holds ? [] : [box]
    })
    const controls = lanes.flatMap((lane) => lane.controls.map((control) => ({ x0: control.center.x - 17 * px, y0: control.center.y - 17 * px, x1: control.center.x + 17 * px, y1: control.center.y + 17 * px })))
    return [...boxes, ...controls]
  }
  const barSelection: BarSelection = { ids: selection, kinds: selected.map((element) => element.kind), locked: lockedIn(selection), allLocked: selected.every((element) => element.locked) }
  const backToCanvas = () => {
    // Done with the bar: the next letter is a tool key, as after a text box closes.
    if (selection.length === 1) afterEdit.current = selection[0]
    container.current?.focus({ preventScroll: true })
  }
  const barActions: BarActions = {
    style: (style) => {
      void commit('element.style', { ids: [...selection], style: styleParams(style) })
      backToCanvas()
    },
    align: (edge) => {
      // The bar's six edges: three line up across (horizontal), three up and down (vertical).
      void commit('arrange.align', { ids: [...selection], ...alignParams(edge) })
      backToCanvas()
    },
    distribute: (axis) => {
      void commit('arrange.distribute', { ids: [...selection], axis })
      backToCanvas()
    },
    tidy: () => {
      void commit('layout.apply', { ids: [...selection] })
      backToCanvas()
    },
    duplicate: () => {
      duplicateIds(selection)
      backToCanvas()
    },
    lock: (locked) => {
      void commit('element.lock', { ids: [...selection], locked })
      backToCanvas()
    },
    order: (placement) => {
      void commit(ORDER_COMMAND[placement], { ids: [...selection] })
      backToCanvas()
    },
    remove: () => {
      deleteIds(selection)
      backToCanvas()
    },
    keys: backToCanvas,
    ...(props.canComment ? { comment: () => props.onComment(null) } : {}),
  }
  // The hint on an empty page: gone as soon as the page holds an element.
  const shownPage = view.page(layerRef.current?.pageId ?? view.pages[0]?.id)
  // The selection bar keeps clear of a selected untitled frame's title line too (a double-click there names it).
  const barAnchor = selected.reduce<Rect | null>((all, element) => {
    if (element.kind !== 'frame' || element.text) return all
    const box = view.rect(element)
    const title = untitledFrameTitle(element.id)
    return box && title ? union(all, { x0: box.x0 + title.x0, y0: box.y0 + title.y0, x1: box.x0 + title.x1, y1: box.y0 + title.y1 }) : all
  }, selBox)
  // An untitled frame says where its title goes (a double-click there names it).
  const untitled = readOnly
    ? []
    : (shownPage?.elements ?? []).flatMap((id) => {
        const element = view.elements.get(id)
        if (element?.kind !== 'frame' || element.text || editing?.id === id || !layerRef.current?.node(id)) return []
        const box = view.rect(element)
        const title = untitledFrameTitle(id)
        const text = sync.fragments.full.get(id)?.text
        if (!box || !title || !text) return []
        const c = center(box)
        return [{ id, x: box.x0 + title.x0, y: box.y0 + title.y1 - text.size * 0.3, size: text.size, family: text.family, turn: element.rotation ? `rotate(${element.rotation} ${c.x} ${c.y})` : undefined }]
      })
  const emptyHint = !readOnly && shownPage != null && shownPage.elements.length === 0 && !editing && !dragActive

  // What the canvas menu's rows can do, from the elements it opened on (and what is inside them).
  const menuState = useMemo<CanvasMenuState | null>(() => {
    if (!menu) return null
    const elements = (menu.ids ?? []).flatMap((id) => view.elements.get(id) ?? [])
    const locked = (menu.ids ?? []).some((id) => view.withDescendants(id).some((inside) => view.elements.get(inside)?.locked))
    return {
      at: menu.at,
      on: menu.ids ? 'elements' : 'canvas',
      readOnly,
      canComment: props.canComment,
      canPaste: clipboard.holding() || typeof navigator.clipboard?.readText === 'function',
      locked,
      allLocked: elements.length > 0 && elements.every((element) => element.locked),
      several: elements.length > 1,
      groups: elements.some((element) => element.kind === 'group'),
    }
  }, [menu, readOnly, props.canComment, view, tick])
  const markLabels = useMemo(
    () => ({ bar: t('marks'), bold: t('markBold'), italic: t('markItalic'), link: t('markLink'), address: t('markLinkAddress'), size: t('textSize'), smaller: t('textSmaller'), larger: t('textLarger'), color: t('textColor'), lineColor: t('textLineColor'), comment: t('commentNew'), swatch: (token: string) => t(`color.${token}`) }),
    [t],
  )
  // Where the text box goes: the element's box and the engine's text frame (a new text: the
  // defaults at the place the tool chose).
  const editFrame = ((): EditFrame | null => {
    if (!editing) return null
    const defaults = textDefaults.current
    if (editing.id == null) {
      const style = editing.style ?? {}
      const size = Number(style.fontSize ?? defaults.fontSize)
      const lineHeight = size * defaults.ratio
      const width = editing.width ?? 0
      const at = editing.at ?? { x: 0, y: 0 }
      const frame: TextFrame = { area: { x0: 0, y0: 0, x1: width, y1: lineHeight }, size, weight: 400, family: defaults.css, lineHeight, align: style.align === 'center' || style.align === 'right' ? style.align : 'left', valign: 'top', wrap: editing.width != null, color: strokeCss(String(style.strokeColor ?? defaults.color), defaults.palette) }
      return { box: { x0: at.x, y0: at.y, x1: at.x + width, y1: at.y + lineHeight }, rotation: 0, text: frame }
    }
    const element = view.elements.get(editing.id)
    const text = sync.fragments.full.get(editing.id)?.text
    if (!element || !text) return null
    if (element.kind === 'connector') {
      // A connector's frame is in world coordinates: the box is the frame's own area.
      const { area } = text
      return { box: area, rotation: 0, text: { ...text, area: { x0: 0, y0: 0, x1: area.x1 - area.x0, y1: area.y1 - area.y0 } } }
    }
    const box = view.rect(element)
    return box ? { box, rotation: element.rotation, text } : null
  })()
  // The text size and colour in the bar: a shape's or a text's (a new text's, before it exists).
  const styleBar = ((): TextStyleBar | null => {
    if (!editing || !editFrame || !(editing.kind === 'shape' || editing.kind === 'text' || editing.kind === 'new-text')) return null
    const color = editing.id == null ? String(editing.style?.strokeColor ?? textDefaults.current.color) : editStyle?.id === editing.id ? editStyle.color : null
    return { fontSize: editFrame.text.size, color, palette: textDefaults.current.palette, colorIsLine: editing.kind === 'shape' }
  })()
  /** A size or colour picked in the bar: on the element at once (one `element.style`), or kept for a new text. */
  const styleEdited = (style: Style) => {
    if (!editing) return
    if (editing.id == null) setEditing({ ...editing, style: { ...editing.style, ...style } })
    else void commit('element.style', { ids: [editing.id], style: styleParams(style) })
  }

  return (
    <div ref={container} className="board-canvas" tabIndex={0} data-testid="board-canvas" data-tool={tool} style={{ cursor }}>
      <svg
        className="board-svg"
        data-testid="board-svg"
        onPointerDown={onPointerDown}
        // A press that opened a text box is the box's: its default action would focus the canvas, and
        // a box that loses the focus commits and closes.
        onMouseDown={(event) => {
          if (editingNow.current) event.preventDefault()
        }}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={() => {
          cancelGesture()
        }}
        onLostPointerCapture={(event) => {
          // The capture went without a release the canvas heard (the release landed elsewhere): the gesture ends as released.
          const now = active.current
          if (now && now.pointerId === event.pointerId) finishGesture(lastInput.current ?? { ...inputOf(event), p: toWorld(now.start.x, now.start.y), clientX: now.start.x, clientY: now.start.y })
        }}
        onPointerLeave={() => {
          pointer.current = null
          eraserRing.current?.setAttribute('visibility', 'hidden')
          if (!active.current) {
            setHover(null)
            setConnectHint(null)
          }
        }}
        onDoubleClick={onDoubleClick}
        onContextMenu={onContextMenu}
      >
        <g ref={world}>
          <g ref={elementsRoot} data-testid="board-elements" />
          <g className="board-overlay" data-testid="board-overlay">
            {hovered && hoverBox ? (
              <g data-testid="board-hover" data-hover={hovered.id}>
                {hovered.kind === 'connector' ? (
                  // Along the connector's real route (the engine's path), once it has answered.
                  hoverRoute?.id === hovered.id ? (
                    <path className="board-hover" data-testid="board-hover-line" d={hoverRoute.path} strokeWidth={1.5 * px} />
                  ) : (
                    <polyline className="board-hover" points={view.route(hovered).map((q) => `${q.x},${q.y}`).join(' ')} strokeWidth={1.5 * px} />
                  )
                ) : hovered.kind === 'stroke' && hovered.points.length > 1 ? (
                  <polyline className="board-hover" points={hovered.points.map((q) => `${q.x},${q.y}`).join(' ')} strokeWidth={1.5 * px} />
                ) : (() => {
                  const own = isBoxed(hovered.kind) && hovered.rotation ? view.rect(hovered) : null
                  const box = own ?? hoverBox
                  const c = center(box)
                  return <rect className="board-hover" x={box.x0} y={box.y0} width={box.x1 - box.x0} height={box.y1 - box.y0} strokeWidth={1.5 * px} transform={own ? `rotate(${hovered.rotation} ${c.x} ${c.y})` : undefined} />
                })()}
              </g>
            ) : null}
            {untitled.map((frame) => (
              <text key={frame.id} className="board-frame-placeholder" data-testid="board-frame-placeholder" data-frame={frame.id} x={frame.x} y={frame.y} fontSize={frame.size} fontFamily={frame.family} transform={frame.turn}>
                {t('frameUntitled')}
              </text>
            ))}
            {/* Under the selection, so a selected connector's end handle on a shape's midpoint stays on top. */}
            {connectHint ? (() => {
              const element = view.elements.get(connectHint.element)
              const box = element ? view.rect(element) : null
              if (!element || !box) return null
              const c = center(box)
              const turn = element.rotation ? `rotate(${element.rotation} ${c.x} ${c.y})` : undefined
              const pressable = connectHint.mode === 'hover'
              return (
                <g data-testid="board-connect-points" data-element={element.id} data-mode={connectHint.mode}>
                  {connectHint.mode === 'target' ? <path className="board-target" data-testid="board-connect-target" d={outlinePath(view.outlineOf(element), box)} transform={turn} strokeWidth={2 * px} /> : null}
                  {CONNECTION_HANDLES.map((item) => {
                    const at = view.boundPoint(element, box, item.anchor)
                    const snapped = connectHint.side === item.side
                    return (
                      <g key={item.side}>
                        {pressable ? <circle className="board-connect-hit" data-handle={`point:${item.side}`} cx={at.x} cy={at.y} r={9 * px} /> : null}
                        <circle className={snapped ? 'board-connect-point board-connect-snapped' : 'board-connect-point'} data-handle={pressable ? `point:${item.side}` : undefined} data-testid={`board-connect-point-${item.side}`} data-snapped={snapped ? 'true' : 'false'} cx={at.x} cy={at.y} r={(snapped ? 6 : 4.5) * px} strokeWidth={1.5 * px} />
                      </g>
                    )
                  })}
                </g>
              )
            })() : null}
            <g data-testid="board-selection" transform={selectionTransform}>
              {preview?.type === 'scale'
                ? null
                : several
                  ? selected.flatMap((element) => memberOutline(element))
                  : selected.map((element) => {
                    // A connector is highlighted along its line, not boxed; hidden while it is dragged.
                    if (element.kind === 'connector') {
                      const route = selectedRoutes.get(element.id)
                      return route?.path && !dragActive ? <path key={element.id} className={single ? 'board-selected-line' : 'board-selected'} d={route.path} strokeWidth={(single ? 6 : 1.5) * px} data-selected={element.id} data-testid="board-connector-highlight" /> : null
                    }
                    // One rotated box is outlined in its own frame (and a resize on its new box).
                    const own = single && (single.rotation || preview?.type === 'resize') && shownSingle ? shownSingle : null
                    const box = own ?? layerRef.current?.worldBox(element.id)
                    if (!box) return null
                    const c = center(box)
                    return <rect key={element.id} className="board-selected" x={box.x0} y={box.y0} width={box.x1 - box.x0} height={box.y1 - box.y0} strokeWidth={1.5 * px} data-selected={element.id} data-testid="board-selection-frame" transform={own && single!.rotation ? `rotate(${single!.rotation} ${c.x} ${c.y})` : undefined} />
                  })}
              {selBox && several ? (() => {
                // One frame round the whole selection, its handles on it.
                const box = shownScale ?? selBox
                return <rect className="board-selection-box" data-testid="board-selection-box" x={box.x0} y={box.y0} width={box.x1 - box.x0} height={box.y1 - box.y0} strokeWidth={px} />
              })() : null}
              {resizable && single && shownSingle
                ? HANDLES.map((handle) => {
                    const point = handlePoint(shownSingle, single.rotation, handle)
                    return <rect key={handle} className="board-handle" data-handle={`resize:${handle}`} data-testid={`board-handle-${handle}`} x={point.x - 4 * px} y={point.y - 4 * px} width={8 * px} height={8 * px} strokeWidth={1.5 * px} transform={single.rotation ? `rotate(${single.rotation} ${point.x} ${point.y})` : undefined} style={{ cursor: handleCursor(handle, single.rotation) }} />
                  })
                : null}
              {shownScale
                ? HANDLES.map((handle) => {
                    const point = handlePoint(shownScale, 0, handle)
                    return <rect key={handle} className="board-handle" data-handle={`resize:${handle}`} data-testid={`board-handle-${handle}`} x={point.x - 4 * px} y={point.y - 4 * px} width={8 * px} height={8 * px} strokeWidth={1.5 * px} style={{ cursor: handleCursor(handle, 0) }} />
                  })
                : null}
              {rotateAt ? <circle className="board-handle" data-handle="rotate:0" data-testid="board-handle-rotate" cx={rotateAt.x} cy={rotateAt.y} r={5 * px} strokeWidth={1.5 * px} style={{ cursor: ROTATE_CURSOR }} /> : null}
              {connectorLook
                ? connectorLook.middles.map((middle) => (
                    <circle key={`mid-${middle.index}`} className="board-bend-handle" data-handle={`bend:${middle.index}`} data-testid={`board-connector-mid-${middle.index}`} cx={middle.at.x} cy={middle.at.y} r={4 * px} strokeWidth={1.5 * px} style={{ cursor: middle.cursor }} />
                  ))
                : null}
              {connectorLook
                ? connectorLook.waypoints.map((point, index) => (
                    <circle key={`bend-${index}`} className="board-handle" data-handle={`waypoint:${index}`} data-testid={`board-connector-waypoint-${index}`} cx={point.x} cy={point.y} r={5 * px} strokeWidth={1.5 * px} style={{ cursor: connectorLook.elbow ? 'pointer' : 'move' }} />
                  ))
                : null}
              {connector && connector.length >= 2
                ? (['start', 'end'] as const).map((terminal) => {
                    const point = terminal === 'start' ? connector[0] : connector[connector.length - 1]
                    return <circle key={terminal} className="board-handle" data-handle={`terminal:${terminal}`} data-testid={`board-connector-${terminal}`} cx={point.x} cy={point.y} r={6 * px} strokeWidth={1.5 * px} style={{ cursor: 'crosshair' }} />
                  })
                : null}
            </g>
            {connectable && single && singleBox
              ? CONNECTION_HANDLES.map((item) => {
                  const at = anchorPoint(singleBox, single.rotation, item.anchor)
                  const normal = rotate(item.normal, { x: 0, y: 0 }, single.rotation)
                  return <circle key={item.side} className="board-connect-handle" data-handle={`connect:${item.side}`} data-testid={`board-connect-${item.side}`} cx={at.x + normal.x * 24 * px} cy={at.y + normal.y * 24 * px} r={5 * px} strokeWidth={1.5 * px} />
                })
              : null}
            {lanes.map((lane) => (
              <g key={lane.direction} className="board-mind-lane" data-testid={`board-mind-lane-${lane.direction}`}>
                <line className="board-mind-stem" x1={lane.edge.x} y1={lane.edge.y} x2={lane.controls[lane.controls.length - 1].center.x} y2={lane.controls[lane.controls.length - 1].center.y} strokeWidth={2 * px} />
                {lane.controls.map((control) => (
                  <g
                    key={control.kind}
                    className={`board-mind-control board-mind-${control.kind}`}
                    role="button"
                    aria-label={control.kind === 'add' ? t('mindAddChild') : control.kind === 'collapse' ? t('mindCollapse') : t('mindExpand', { count: control.count ?? 0 })}
                    data-testid={`board-mind-${control.kind}-${lane.direction}`}
                    onPointerDown={(event) => {
                      note(`down mind ${control.kind}`)
                      event.preventDefault()
                      event.stopPropagation()
                    }}
                    onPointerUp={(event) => {
                      note(`up mind ${control.kind}`)
                      event.stopPropagation()
                      if (!single) return
                      if (control.kind === 'add') growMap(single.id, false, lane.direction === 'down' ? undefined : lane.direction)
                      else void commit('mindmap.collapse', { id: single.id, collapsed: !sync.view.elements.get(single.id)?.mindMapCollapsed })
                    }}
                  >
                    <circle cx={control.center.x} cy={control.center.y} r={17 * px} fill="transparent" />
                    <circle className="board-mind-dot" cx={control.center.x} cy={control.center.y} r={11 * px} strokeWidth={2 * px} />
                    {control.kind === 'expand' ? (
                      <text x={control.center.x} y={control.center.y} fontSize={9.5 * px} textAnchor="middle" dominantBaseline="central">
                        {(control.count ?? 0) > 99 ? '99+' : String(control.count ?? 0)}
                      </text>
                    ) : (
                      <path d={`M${control.center.x - 4.5 * px} ${control.center.y}h${9 * px}${control.kind === 'add' ? `M${control.center.x} ${control.center.y - 4.5 * px}v${9 * px}` : ''}`} strokeWidth={2 * px} />
                    )}
                  </g>
                ))}
              </g>
            ))}
            {drops.map((id) => {
              const element = view.elements.get(id)
              const box = element ? view.rect(element) : null
              return box ? <rect key={id} className="board-drop-target" data-testid="board-drop-target" data-frame={id} x={box.x0} y={box.y0} width={box.x1 - box.x0} height={box.y1 - box.y0} strokeWidth={2 * px} /> : null
            })}
            {draft?.type === 'shape' ? (
              draft.picture ? (
                // The engine's picture of the shape being drawn, stretched to the box (its lines keep their width).
                <svg className="board-draft-shape" data-testid="board-draft-shape" data-shape={draft.shape} x={draft.box.x0} y={draft.box.y0} width={Math.max(draft.box.x1 - draft.box.x0, 1e-3)} height={Math.max(draft.box.y1 - draft.box.y0, 1e-3)} viewBox={draft.picture.viewBox} preserveAspectRatio="none" overflow="visible" dangerouslySetInnerHTML={{ __html: draft.picture.body }} />
              ) : (
                <rect className="board-draft" data-testid="board-draft-shape" data-shape={draft.shape} x={draft.box.x0} y={draft.box.y0} width={draft.box.x1 - draft.box.x0} height={draft.box.y1 - draft.box.y0} strokeWidth={px} />
              )
            ) : null}
            {draft?.type === 'rect' ? <rect className={draft.dashed ? 'board-brush' : 'board-draft'} x={draft.box.x0} y={draft.box.y0} width={draft.box.x1 - draft.box.x0} height={draft.box.y1 - draft.box.y0} strokeWidth={px} /> : null}
            {draft?.type === 'routes'
              ? draft.routes.map((route, index) => (
                  // The connector as the engine will draw it (connector.getRoute): its own SVG.
                  <g key={route.id ?? index} className="board-live" data-testid="board-live-line" data-connector={route.id ?? undefined} dangerouslySetInnerHTML={{ __html: route.svg }} />
                ))
              : null}
            {draft?.type === 'pen' ? (
              // The stroke as the engine will draw it: its colour, width (board units) and opacity.
              <polyline className={draft.highlight ? 'board-pen board-highlight' : 'board-pen'} data-testid="board-pen-draft" points={draft.points.map((q) => `${q.x},${q.y}`).join(' ')} strokeWidth={draft.width} style={{ stroke: draft.color }} opacity={draft.opacity} />
            ) : null}
            {mindDrop ? (
              mindDrop.kind === 'onto' ? (
                <rect className="board-mind-drop" data-testid="board-mind-drop" data-kind="onto" data-parent={mindDrop.parent} x={mindDrop.mark.x0 - 4 * px} y={mindDrop.mark.y0 - 4 * px} width={mindDrop.mark.x1 - mindDrop.mark.x0 + 8 * px} height={mindDrop.mark.y1 - mindDrop.mark.y0 + 8 * px} rx={6 * px} strokeWidth={2} />
              ) : (
                <line className="board-mind-drop" data-testid="board-mind-drop" data-kind="between" data-parent={mindDrop.parent} data-index={mindDrop.index} x1={mindDrop.mark.x0} y1={mindDrop.mark.y0} x2={mindDrop.mark.x1} y2={mindDrop.mark.y1} strokeWidth={4} />
              )
            ) : null}
            {tool === 'eraser' ? <circle ref={eraserRing} className="board-eraser-ring" data-testid="board-eraser-ring" cx={0} cy={0} r={ERASER_RADIUS * px} strokeWidth={1.5} visibility="hidden" /> : null}
            {guides.map((guide, index) =>
              guide.axis === 'x' ? (
                <line key={index} className="board-guide" x1={guide.position} y1={guide.start} x2={guide.position} y2={guide.end} strokeWidth={px} />
              ) : (
                <line key={index} className="board-guide" x1={guide.start} y1={guide.position} x2={guide.end} y2={guide.position} strokeWidth={px} />
              ),
            )}
          </g>
        </g>
      </svg>
      {editing && editFrame ? (
        <TextEditor
          key={editing.session}
          editing={editing}
          frame={editFrame}
          viewport={store}
          placeholder={t('textPlaceholder')}
          labels={markLabels}
          styleBar={styleBar}
          onStyle={styleEdited}
          commitRef={commitEditor}
          live={writtenLive(liveText, editing) ? {
            text: sync.view.elements.get(editing.id ?? '')?.text ?? '',
            write: (baseText, text) => commit('element.setText', { id: editing.id, baseText, text }),
          } : undefined}
          onRange={setTextRange}
          onQuote={(text) => {
            quote.current = editing.id ? { id: editing.id, text } : null
          }}
          onComment={editing.id && props.canComment ? () => props.onComment(null) : undefined}
          onCommit={commitText}
        />
      ) : null}
      <CommentPins layer={layerRef} store={store} sync={sync} page={page} revision={tick} place={props.place} />
      <Collaboration surface={container} layer={layerRef} store={store} sync={sync} page={page} selection={selection}
        range={editing && editing.id === textRange?.focus.object ? textRange : null} />
      {barShown && selBox ? <SelectionBar selection={barSelection} style={barStyle?.key === selectionKey ? barStyle.value : null} anchor={barAnchor ?? selBox} clear={barClear} viewport={store} others={barOthers} actions={barActions} commentOnly={readOnly} t={t} /> : null}
      {emptyHint ? (
        <div className="board-empty-hint" data-testid="board-empty-hint">
          <p>{t('emptyHintTools')}</p>
          <p>{t('emptyHintLibrary')}</p>
          <p>{t('emptyHintKeys')}</p>
        </div>
      ) : null}
      {props.toolLock && !readOnly ? (
        <Button size="2xs" variant="secondary" pressed className="board-tool-lock" title={t('toolLockOff')} onClick={props.onToolLock} data-testid="board-tool-lock">
          <LockIcon size={14} strokeWidth={ICON_STROKE} aria-hidden="true" />
          <span>{t('toolLockOn')}</span>
        </Button>
      ) : null}
      <CanvasMenu menu={menuState} t={t} onAction={onMenu} onClose={() => setMenu(null)} />
      {props.minimap === false ? null : <Minimap area={props.area} page={page} revision={props.revision} render={props.render} viewport={store} onCenter={(x, y) => applyView({ x: x - viewport.current.width / viewport.current.zoom / 2, y: y - viewport.current.height / viewport.current.zoom / 2 })} label={t('minimap')} />}
    </div>
  )
}

/** What the flow tests and a maintainer's desktop check read from the page. */
type BoardWindow = Window & {
  kitBoard?: {
    viewport: () => Viewport
    setViewport: (next: Partial<Viewport>) => void
    mounts: () => number
    resetMounts: () => void
    fragmentRequests: () => number
    shown: () => string[]
    worldBox: (id: string) => Rect | null
    endPoints: (id: string) => Point[]
    selection: () => string[]
    parent: (id: string) => string | null
    trace: () => string[]
    textMetrics: (request: string) => Promise<string>
    /** The address a picture's asset loads from, through the one resolver (`board/pictures.ts`): the host's store. */
    pictureUrl: (ref: string) => Promise<string | null>
    /** Moves `ids` as a drag's commit does: command sent → change shown, in ms. */
    move: (ids: string[], dx: number, dy: number) => Promise<number>
    /**
     * What a paste event on the canvas does with this content, at the pointer (for a browser
     * whose test cannot construct a ClipboardEvent carrying files; web/tests/editing.mjs says which it used).
     */
    paste: (files: File[], text?: string | null) => void
    /** What a drop of `files` at a client point of the frame does (likewise for a DragEvent). */
    drop: (files: File[], clientX: number, clientY: number) => void
    /** The element under the pointer that the hover outline marks (select tool), or null. */
    hover: () => string | null
    /** The gesture under way: its kind, and whether it is still a press or already a drag. */
    gesture: () => { type: string; phase: 'pressed' | 'dragging' } | null
    /** Where the overlay draws the selection's frame (board coordinates, unrotated box and its rotation) and the hover outline. */
    overlay: () => OverlayInfo
    /** What the edge scroller last saw (for a failing test to print). */
    edgeScroll: () => ReturnType<EdgeScroller['state']> | null
    /** The shape a connector end would go to (or whose side midpoints the select tool shows), with those midpoints. */
    connectHint: () => (ConnectHint & { points: Array<{ side: string; x: number; y: number }> }) | null
    /** The connectors the gesture under way previews, as the engine answered them (without their SVG). */
    draft: () => Array<Omit<Route, 'svg'>> | null
    /** Asks the engine how connectors would be drawn (`connector.getRoute`), without their SVG. */
    routes: (request: RouteRequest) => Promise<Array<Omit<Route, 'svg'>>>
    /** A selected connector's corners and path as its selected look draws them. */
    selectedRoute: (id: string) => { points: Point[]; path: string } | null
    /** Where a dragged mind-map node would go (the drop indicator's target and mark), or null. */
    mindDrop: () => MindDrop | null
    /** The stroke the pen or highlighter is drawing: its points and the colour, width and opacity it is drawn with. */
    penDraft: () => { points: Point[]; color: string; width: number; opacity: number } | null
  }
}

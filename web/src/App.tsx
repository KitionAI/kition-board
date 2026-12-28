import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  EditorFrame,
  KitEditorProvider,
  assetUrl,
  getAsset,
  hostKeepsAssets,
  putAsset,
  KitElement,
  Panel,
  ToolRail,
  catalogTabs,
  createKitStrings,
  fileMenu,
  toast,
  useKitEditor,
  useKitEditorState,
  useKitSession,
  withObjectLease,
  useUi,
  type CommentAnchor,
  type CommentsOptions,
  type ExportOptions,
  type FrameTab,
  type HostConnection,
  type KitCanvasHandle,
  type KitCommand,
  type KitEngineInfo,
  type KitViewState,
  type MenuRow,
  type Phrases,
  type RailTool,
} from '@kition/base/editor'
import { BoardCanvas, type BoardCanvasApi } from './canvas/BoardCanvas'
import type { PlaceRequest } from './canvas/CommentPins'
import type { Point } from './board/geometry'
import type { DocumentArea } from './canvas/Minimap'
import { useDocumentTheme } from './documentTheme'
import { BoardSync, type BoardEngine } from './board/sync'
import { agentParams, boardScope, installBoardLeases } from './board/leases'
import { elementLabel, pinPage, pinSpot, type PinAnchor } from './board/comments'
import { useBoardViewState } from './board/viewState'
import { pictureMime, pictureParams, type KeepPicture } from './board/clipboard'
import { relativePath, workspacePath } from './board/paths'
import { PictureResolver, PicturesUnavailable, drawnWithPictures, keepPicture as keepInStore, type AssetStore, type Drawn } from './board/pictures'
import { engineManifest } from './engine'
import { CATALOGS, counted, summary } from './strings'
import { styleParams, type Style } from './board/style'
import { graphOf } from './board/mindmap'
import { CardSection, LinkDialog, type CardState } from './panels/Cards'
import { FromTextDialog, type TextFormat, type TextPreview } from './panels/FromTextDialog'
import { PageTabs, type PageTab } from './panels/PageTabs'
import { PresetGallery } from './panels/PresetGallery'
import { MindMapSection, type MindNodeState } from './panels/MindMapSection'
import { ShapeLibrary, isPreviews, type ShapeDrag } from './panels/ShapeLibrary'
import { boardShortcuts } from './shortcuts'
import { DOCUMENT_THEME_ROWS, INSERT_ENGINE_ROWS, INSERT_TOOLS, MENU_ORDER, ORDER_ROWS, VIEW_MENUS, boardMenus, kitRowEdits } from './menus'
import manifest from '../../kit.json'
import { StylePanel, type ShapeChoice, type StyleContext, type StyleTarget } from './panels/StylePanel'
import { HIGHLIGHT_STYLE, PICTURE_EXTENSIONS, TOOLS, shapeIcon, type Tool } from './tools'

/** What the editor reads from the engine's `inspect()`. */
type BoardState = { elements: number; pages: PageTab[]; page: string | null; area: DocumentArea | null }

function describe(info: KitEngineInfo): BoardState {
  const inspected = info.inspected as { elements?: number; pages?: { id?: unknown; name?: unknown }[]; page?: string | null; area?: DocumentArea }
  const pages = Array.isArray(inspected.pages) ? inspected.pages.flatMap((page) => (typeof page.id === 'string' ? [{ id: page.id, name: typeof page.name === 'string' ? page.name : '' }] : [])) : []
  return { elements: inspected.elements ?? 0, pages, page: inspected.page ?? null, area: inspected.area ?? null }
}

/** The tab the editor opens on (in Classic). */
const DEFAULT_TAB = 'Edit'

const message = (error: unknown) => (error instanceof Error ? error.message : String(error))

/** Whether `command` needs nothing but the selected elements' ids. */
function idsOnly(command: KitCommand | undefined) {
  const schema = command?.schema as Record<string, { required?: boolean }> | null | undefined
  if (!schema || !schema.ids) return false
  return Object.entries(schema).every(([name, field]) => name === 'ids' || !field.required)
}

/** `value`, or the earlier one while it is equal (so memos that depend on it hold). */
function useStable<T>(value: T): T {
  const kept = useRef(value)
  if (JSON.stringify(kept.current) !== JSON.stringify(value)) kept.current = value
  return kept.current
}

/**
 * The board editor: kit-editor's frame (menus from the engine's commands, the tool rail, the status
 * bar) around the board canvas, which draws the engine's SVG fragments over the page KDM state and
 * sends each gesture as one engine command (R2c).
 */
export function App({ host, phrase }: { host: HostConnection; phrase?: Phrases }) {
  const t = useMemo(() => createKitStrings(CATALOGS, host.init.locale), [host])
  const engine = useMemo(engineManifest, [])
  const board = useRef<BoardSync | null>(null)
  const pageRef = useRef<string | null>(null)
  const scope = useCallback((command: string, params: Record<string, unknown>) =>
    boardScope(board.current?.view, pageRef.current, command, params), [])
  useEffect(() => installBoardLeases(host, () => board.current?.view), [host])
  // The person's view (page and camera) as the host keeps it after each save (board/viewState.ts).
  const keptView = useRef<(() => KitViewState | undefined) | null>(null)
  const opened = useKitSession(host, engine, describe, {
    agentLeaseScope: async (command, params) => {
      await board.current?.pull()
      // The agent names its objects by their typed ids; the leases name them by identity.
      return scope(command, agentParams(params))
    },
    viewState: () => keptView.current?.(),
  })
  const plainRun = opened.run
  const run: typeof plainRun = useCallback(async (command, params = {}, ...rest) => {
    const key = host.init.capabilities.includes('lease') && scope(command, params)
    if (!key) return plainRun(command, params, ...rest)
    let result: string | null = null
    // A thread is taken with the comment permission, which a person who may only comment has.
    await withObjectLease(host, key, async () => { result = await plainRun(command, params, ...rest) }, command.startsWith('comment.') ? { permission: 'comment' } : undefined)
    return result
  }, [host, plainRun, scope])
  const session = { ...opened, run }
  const [selection, setSelection] = useState<string[]>([])
  const selectionRef = useRef(selection)
  selectionRef.current = selection
  // The page shown: a menu's page command (View › Rename page, Duplicate page, ...) starts on it.
  pageRef.current = session.state?.page ?? null
  const defaults = useCallback((command: KitCommand) => {
    const schema = (command.schema ?? {}) as Record<string, unknown>
    const out: Record<string, unknown> = {}
    if ('ids' in schema && selectionRef.current.length) out.ids = selectionRef.current
    if ('id' in schema && selectionRef.current.length === 1) out.id = selectionRef.current[0]
    if ('page' in schema && pageRef.current) out.page = pageRef.current
    return out
  }, [])
  const editor = useKitEditorState(session, host, t, 'board', phrase, defaults)
  return (
    <KitEditorProvider editor={editor}>
      <BoardEditor board={board} session={session} selection={selection} onSelection={setSelection} selectionRef={selectionRef} phrase={phrase} keptView={keptView} />
    </KitEditorProvider>
  )
}

type Session = ReturnType<typeof useKitSession<BoardState>>

function BoardEditor({ board, session, selection, onSelection, selectionRef, phrase, keptView }: { board: { current: BoardSync | null }; session: Session; selection: string[]; onSelection: (ids: string[]) => void; selectionRef: { current: string[] }; phrase?: Phrases; keptView: { current: (() => KitViewState | undefined) | null } }) {
  const editor = useKitEditor()
  const ui = useUi()
  const { host, t } = editor
  const { doc, state, change } = session
  const [sync, setSync] = useState<BoardSync | null>(null)
  const [tool, setTool] = useState<Tool>('select')
  const [shapeKind, setShapeKind] = useState('rectangle')
  // The shape picker beside the rail's Shape button (panels/ShapeLibrary.tsx).
  const [picker, setPicker] = useState(false)
  // Tool lock (Q): a drawing tool stays after it made something.
  const [toolLock, setToolLock] = useState(false)
  const toggleToolLock = useCallback(() => setToolLock((on) => !on), [])
  const [zoom, setZoom] = useState(1)
  // What the drawing tools give new elements: only the fields the person chose (the rest are the kind's defaults).
  const [drawStyle, setDrawStyle] = useState<Style>({})
  const [highlightStyle, setHighlightStyle] = useState<Style>({ ...HIGHLIGHT_STYLE })
  const canvas = useRef<KitCanvasHandle>(null)
  const canvasApi = useRef<BoardCanvasApi>(null)
  const latest = useRef(session)
  latest.current = session
  const readOnly = host.readOnly === true
  // The host's asset store (Kit UI protocol section 7k): pictures are kept there, the board holds
  // their references (`board/pictures.ts`).
  const assets = useMemo<AssetStore>(
    () => ({
      keeps: () => hostKeepsAssets(host),
      put: (bytes, mime, name) => putAsset(host, bytes, mime, name),
      get: (ref) => getAsset(host, ref),
      url: (ref) => assetUrl(host, ref),
    }),
    [host],
  )
  // The one resolver of pictures: the canvas's addresses and the engine's bytes.
  const pictures = useMemo(
    () =>
      doc
        ? new PictureResolver(assets, {
            wanted: async () => JSON.parse(await doc.invoke<string>('wantedPictures')) as string[],
            give: (ref, bytes) => doc.invoke<boolean>('addPicture', ref, bytes),
          })
        : null,
    [assets, doc],
  )
  // Bumped when the engine took picture bytes or a font, so what it draws (the minimap) is drawn again.
  const [picturesGiven, setPicturesGiven] = useState(0)
  /** Keeps a picture in the host's store, refused with the person's notice where it keeps none; the engine gets the bytes at once. */
  const keepPicture = useCallback<KeepPicture>(
    async (picture) => {
      const image = await keepInStore(assets, picture, t('picturesUnavailable'))
      if (await pictures?.give(image.asset, picture.bytes)) setPicturesGiven((count) => count + 1)
      return image
    },
    [assets, pictures, t],
  )

  // The page KDM state, loaded once the engine opened the board.
  useEffect(() => {
    if (!doc) return undefined
    let current = true
    let opened: BoardSync | null = null
    // A font the engine got late (Korean's, once the board's text wants it) lays text out again:
    // the fragments the page has, and the minimap. One that came before the page opened the board
    // is caught up with then.
    let late = false
    const relay = (made: BoardSync) => void made.fontsCame().catch((error: unknown) => toast('error', t('syncFailed'), message(error)))
    const stopFonts = doc.onResources(() => {
      late = true
      if (opened) relay(opened)
      setPicturesGiven((count) => count + 1)
    })
    const engine: BoardEngine = {
      snapshot: () => doc.invoke<Uint8Array>('snapshot'),
      exportChanges: (since) => latest.current.kdmState.exportChanges(since),
      elementSvg: (request) => doc.invoke<string>('elementSvg', request),
      pictureUrl: (ref) => pictures?.url(ref) ?? Promise.resolve(null),
      textMetrics: (request) => doc.invoke<string>('textMetrics', request),
      shapePreviews: async () => JSON.parse(await doc.execute('shape.previews', {})) as unknown,
      connectorRoute: async (request) => JSON.parse(await doc.execute('connector.getRoute', request)) as unknown,
    }
    void BoardSync.open(engine)
      .then((made) => {
        if (!current) return made.close()
        opened = made
        board.current = made
        setSync(made)
        if (late) relay(made)
      })
      .catch((error: unknown) => toast('error', t('openFailed'), message(error)))
    return () => {
      current = false
      stopFonts()
      board.current = null
      opened?.close()
      setSync(null)
    }
  }, [board, doc, pictures, t])

  // The engine draws the pictures it shows with their bytes from the host's store: handed over at
  // open and after every change (a picture inserted, pasted, or brought by a collaborator).
  useEffect(() => {
    if (pictures) void pictures.feedEngine().then((took) => took && setPicturesGiven((count) => count + 1))
  }, [change.revision, pictures])

  // What the engine writes or draws for someone waits for those bytes, and the person is told of
  // the pictures that did not come.
  useEffect(() => {
    if (!doc || !pictures) return undefined
    const { execute } = doc
    const drawing = {
      drawnBy: async (command: string, params: Record<string, unknown>) => JSON.parse(await doc.invoke<string>('drawnBy', command, JSON.stringify(params))) as Drawn,
      pageRange: (ids: string[]) => doc.invoke<string>('pageRange', ids),
      hand: async (refs: string[]) => {
        if (await pictures.hand(refs)) setPicturesGiven((count) => count + 1)
      },
    }
    doc.execute = drawnWithPictures(execute.bind(doc), drawing, (note) => toast.warning(t('picturesLeftOut'), { description: note }))
    return () => {
      doc.execute = execute
    }
  }, [doc, pictures, t])

  // Every change of the engine's board (a command, an agent, undo, a collaborator) reaches the page.
  useEffect(() => {
    if (sync) void sync.pull().catch((error: unknown) => toast('error', t('syncFailed'), message(error)))
  }, [change.revision, sync, t])

  // The person's view: the page and camera kept for them, read before the canvas draws.
  const activatePage = useCallback((page: string) => latest.current.run('page.activate', { page }), [])
  const cameraNow = useCallback(() => canvas.current?.view() ?? null, [])
  const view = useBoardViewState({ host, doc, pages: state?.pages ?? null, page: state?.page ?? null, activate: activatePage, camera: cameraNow })
  keptView.current = view.current

  // Comments (KitCommon CM-C; comments-by-hand-1216): the frame's button and panel over the
  // engine's `comment.*`; the pins are the canvas's (CommentPins), and a press on one shows its
  // thread beside it. A new thread goes, in this order, at the point of the board a menu was opened
  // at; on the element whose text box is open, carrying the words selected there as its quote; on
  // the selected elements; else at a place the person presses on the board (Escape cancels).
  // Selecting a thread in the panel goes to its place (its page, the view, its elements selected).
  const goToThread = useCallback(
    (anchor: PinAnchor) => {
      const view = sync?.view
      if (!view) return
      const page = pinPage(anchor, (id) => view.pageOf(id)?.id ?? null)
      if (!page) return
      const reveal = () => {
        const box = (id: string) => {
          const element = view.elements.get(id)
          return element ? view.rect(element) : null
        }
        const spot = pinSpot(anchor, page, (id) => view.pageOf(id)?.id === page, box)
        if (spot) canvasApi.current?.reveal({ x0: spot.x - 40, y0: spot.y - 40, x1: spot.x + 40, y1: spot.y + 40 })
        const ids = (anchor.ids ?? []).filter((id) => view.pageOf(id)?.id === page)
        if (ids.length) onSelection(ids)
      }
      if (page === latest.current.state?.page) reveal()
      else void activatePage(page).then(() => requestAnimationFrame(() => requestAnimationFrame(reveal)))
    },
    [activatePage, onSelection, sync],
  )
  const canComment = (host.init.document.comments ? host.init.document.comments.canComment === true : !readOnly) && editor.byId.has('comment.add')
  const [placeRequest, setPlaceRequest] = useState<PlaceRequest | null>(null)
  // The point of the board a menu's New comment was chosen at, for the next anchor.
  const commentAt = useRef<Point | null>(null)
  const pointAnchor = useCallback(
    (page: string, point: Point): CommentAnchor => {
      const name = latest.current.state?.pages.find((item) => item.id === page)?.name ?? ''
      return { page, point: { x: Math.round(point.x), y: Math.round(point.y) }, label: t('commentPoint', { page: name }) }
    },
    [t],
  )
  /** Asks the person for a place: the anchor at the point they press on the shown page, or null. */
  const askPlace = useCallback(
    (page: string) =>
      new Promise<CommentAnchor | null>((resolve) => {
        const request: PlaceRequest = {
          hint: t('commentPlace'),
          answer: (point) => {
            setPlaceRequest((now) => (now === request ? null : now))
            resolve(point ? pointAnchor(page, point) : null)
          },
        }
        setPlaceRequest(request)
      }),
    [pointAnchor, t],
  )
  const runComment = editor.run
  /** New comment from the canvas (its menu, the selection's bar, the text box): at `at`, or on what is selected. */
  const newComment = useCallback(
    (at: Point | null) => {
      commentAt.current = at
      void runComment('comment.add')
    },
    [runComment],
  )
  const commentOptions = useMemo<CommentsOptions>(
    () => ({
      markerVariant: () => 'pin',
      markers: 'kit',
      selectionAnchor: () => {
        const view = sync?.view
        const page = latest.current.state?.page
        const at = commentAt.current
        commentAt.current = null
        if (!view || !page) return null
        if (at) return pointAnchor(page, at)
        const label = (id: string) => elementLabel(view.elements.get(id)?.text, t('commentElement'))
        const quote = canvasApi.current?.textQuote()
        if (quote && view.pageOf(quote.id)?.id === page) return { ids: [quote.id], page, quote: quote.text, label: label(quote.id) }
        const ids = selectionRef.current.filter((id) => view.pageOf(id)?.id === page).slice(0, 100)
        if (ids.length) return { ids, page, label: label(ids[0]) }
        return askPlace(page)
      },
      onActivate: (thread) => goToThread(thread.anchor),
    }),
    [askPlace, goToThread, pointAnchor, selectionRef, sync, t],
  )

  const { byId } = editor
  // Insert › From text…: the dialog with the live preview.
  const [fromText, setFromText] = useState(false)
  // The rail's tool for an Insert row (set once the rail's handler exists, below).
  const railRow = useRef<(id: string) => void>(() => undefined)
  // Menu rows that work on the selection run on it; New page shows the page it makes (the editor
  // has no other way to reach it); the rest open their dialog.
  const onCommand = useCallback(
    (id: string) => {
      const ids = selectionRef.current
      if (id === 'page.add') void editor.run(id, { activate: true })
      else if (ids.length && idsOnly(byId.get(id))) void editor.run(id, { ids })
      else void editor.run(id)
    },
    [byId, editor, selectionRef],
  )
  const onCommandRef = useRef(onCommand)
  onCommandRef.current = onCommand
  const stableCommand = useCallback((id: string) => onCommandRef.current(id), [])
  // The editor's own rows (`kit:` in menus.ts), set below once their handlers exist.
  const kitRow = useRef<(command: string) => void>(() => undefined)
  const stableKitCommand = useCallback((command: string) => kitRow.current(command), [])
  // The view's toggles (View › Minimap, Style panel): what the person sees, never saved.
  const [minimapShown, setMinimapShown] = useState(true)
  const [panelShown, setPanelShown] = useState(true)
  // The board's color scheme: the host's, or the person's choice for the document area alone (View › Document theme).
  const { theme: documentTheme, setTheme: setDocumentTheme, scheme } = useDocumentTheme('kit.board')
  const checked = useCallback(
    (command: string) => {
      if (command === 'kit:view.minimap') return minimapShown
      if (command === 'kit:view.stylePanel') return panelShown
      const row = DOCUMENT_THEME_ROWS.find(({ name }) => command === `kit:${name}`)
      return row && row.theme === documentTheme
    },
    [documentTheme, minimapShown, panelShown],
  )
  // A read-only board's menus hold no row that edits (Page's Add page, Insert's tools, …): absent, not disabled.
  const editingRow = useCallback((row: MenuRow) => (row.command.startsWith('kit:') ? kitRowEdits(row.command) : byId.get(row.command)?.mutates === true), [byId])
  const menus = useMemo(() => boardMenus(t), [t])
  const tabs = useMemo(
    (): FrameTab[] => {
      const own = catalogTabs(menus, {
        phrase,
        view: VIEW_MENUS,
        onCommand: stableCommand,
        onKitCommand: stableKitCommand,
        checked,
        ...(readOnly ? { hidden: editingRow } : {}),
      })
      return [
        // KitCommon CM-S1: the File menu's rows from the SDK (Export…, Print…, Properties…), kept in a read-only board.
        { id: 'File', label: phrase ? phrase('File') : 'File', view: true, menu: { rows: fileMenu({ byId, host, t }) } },
        ...MENU_ORDER.flatMap((id) => own.filter((tab) => tab.id === id)),
      ]
    },
    [byId, checked, editingRow, host, menus, phrase, readOnly, stableCommand, stableKitCommand, t],
  )

  const run = useCallback((command: string, params: Record<string, unknown>) => latest.current.run(command, params), [])

  // Page › Duplicate page and Delete page (and the palette's rows) act on the page shown, as its
  // tab's menu does: the copy is shown; the board's last page stays. Rename page and Move page ask
  // for the name or the place (the engine's dialog, on the page shown).
  const { opens } = editor
  const runCommand = editor.run
  useEffect(() => {
    if (readOnly) return undefined
    const shown = () => latest.current.state?.page ?? null
    const removals = [
      opens('page.duplicate', () => {
        const page = shown()
        if (!page) return
        void runCommand('page.duplicate', { page }).then((answer) => {
          const copy = answer ? (JSON.parse(answer) as { id?: unknown }).id : null
          if (typeof copy === 'string') void runCommand('page.activate', { page: copy })
        })
      }),
      opens('page.delete', () => {
        const page = shown()
        if (page && (latest.current.state?.pages.length ?? 0) > 1) void runCommand('page.delete', { page })
      }),
    ]
    return () => removals.forEach((remove) => remove())
  }, [opens, readOnly, runCommand])

  // Rows that work on the selection (Edit › Duplicate and Delete, Arrange › Group, Ungroup, Lock and
  // Fit frame to content, and the palette's) do what their keys do on it, without the parameters
  // dialog; with nothing selected they open the dialog as before.
  const { setDialog } = editor
  useEffect(() => {
    if (readOnly) return undefined
    const ask = (id: string) => {
      const command = latest.current.doc ? byId.get(id) : undefined
      if (command) setDialog(command)
    }
    const onSelection = (id: string, act: (ids: string[]) => boolean) => () => {
      const ids = selectionRef.current
      if (!ids.length || !act(ids)) ask(id)
      canvasApi.current?.focus()
    }
    const removals = [
      opens('edit.duplicate', onSelection('edit.duplicate', () => (canvasApi.current?.duplicate(), true))),
      opens('edit.delete', onSelection('edit.delete', () => (canvasApi.current?.remove(), true))),
      opens('arrange.group', onSelection('arrange.group', (ids) => ids.length > 1 && (canvasApi.current?.group(), true))),
      opens('arrange.ungroup', onSelection('arrange.ungroup', () => (canvasApi.current?.ungroup(), true))),
      opens('element.lock', onSelection('element.lock', (ids) => {
        const locked = ids.every((id) => board.current?.view.elements.get(id)?.locked === true)
        void runCommand('element.lock', { ids, locked: !locked })
        return true
      })),
      opens('frame.fit', onSelection('frame.fit', (ids) => {
        if (ids.length !== 1 || board.current?.view.elements.get(ids[0])?.kind !== 'frame') return false
        void runCommand('frame.fit', { id: ids[0] })
        return true
      })),
    ]
    return () => removals.forEach((remove) => remove())
  }, [board, byId, opens, readOnly, runCommand, selectionRef, setDialog])

  /** Where something placed without a gesture goes: its top-left for a `w` × `h` box in the middle of the view. */
  /** A box of `w` × `h` in the middle of the view, as a `frame` (undefined without a view). */
  const middle = useCallback((w: number, h: number) => {
    const view = canvas.current?.view()
    return view ? { x: view.x + view.width / view.zoom / 2 - w / 2, y: view.y + view.height / view.zoom / 2 - h / 2, width: w, height: h } : undefined
  }, [])

  /**
   * Runs a card command on a workspace file the person picked (`picked`, the host's workspace path;
   * `params.file` its path from the board's folder): the file's bytes are lent to the engine under
   * that name for the run (so a board card that would show the board it is on is refused), and the
   * command runs through the session. kit-editor's `run` lends file parameters through KitFiles
   * handles only, which a host picking workspace paths (`host.pick`) does not give; a file that
   * cannot be read still makes its card, with its target's state unknown.
   */
  const runOnFile = useCallback(
    async (command: string, params: Record<string, unknown>, picked: string) => {
      const doc = latest.current.doc
      const name = typeof params.file === 'string' ? params.file : null
      let lent = false
      if (doc && name) {
        try {
          const { bytes } = await host.files.read(picked)
          await doc.lendHandle(name, bytes)
          lent = true
        } catch {
          // Unreadable: the card is made without what the file says.
        }
      }
      try {
        return await latest.current.run(command, params)
      } finally {
        if (lent && doc && name) await doc.lendHandle(name, null).catch(() => undefined)
      }
    },
    [host],
  )

  /** Runs a command that makes elements, then selects them once they are on the page; `from`: the picked file, as `runOnFile` takes it. */
  const place = useCallback(
    async (command: string, params: Record<string, unknown>, roots = false, from?: string) => {
      const answer = from ? await runOnFile(command, params, from) : await editor.run(command, params)
      const parsed = answer ? (JSON.parse(answer) as { id?: string; ids?: string[] }) : {}
      const created = parsed.id ? [parsed.id] : (parsed.ids ?? [])
      await sync?.pull(created)
      // A preset selects its outermost elements, not everything inside them.
      const made = new Set(created)
      const picked = roots && sync ? created.filter((id) => !made.has(sync.view.elements.get(id)?.parent ?? '')) : created
      if (picked.length) onSelection(picked)
      // The keys (Delete, Undo, the tool letters) go to the canvas again.
      canvasApi.current?.focus()
      return created
    },
    [editor, onSelection, runOnFile, sync],
  )

  // Cards: a workspace file the person picks (stored relative to the board's folder), or a link.
  const [linkDialog, setLinkDialog] = useState<{ id: string | null; url: string; title: string } | null>(null)
  const pickTarget = useCallback(async () => {
    const path = await host.pick(t('pickCard'), [])
    return path ? { file: relativePath(host.init.document.path, path), picked: path } : null
  }, [host, t])
  const insertCard = useCallback(async () => {
    try {
      const target = await pickTarget()
      if (!target) return
      const frame = middle(320, 200)
      await place('card.add', { file: target.file, ...(frame ? { frame } : {}) }, false, target.picked)
    } catch (error) {
      toast('error', t('cardFailed'), message(error))
    }
  }, [middle, pickTarget, place, t])
  const placeLink = useCallback(
    (url: string, title: string) => {
      const dialog = linkDialog
      setLinkDialog(null)
      if (!dialog) return
      if (dialog.id) void editor.run('card.setTarget', { id: dialog.id, url, ...(title ? { title } : {}) })
      else {
        const frame = middle(320, 120) ?? { x: 40, y: 40, width: 320, height: 120 }
        void place('card.add', { url, frame, ...(title ? { title } : {}) })
      }
    },
    [editor, linkDialog, middle, place],
  )

  /**
   * Picture: the person picks a workspace picture; its bytes go to the host's asset store and the
   * board gets their reference in the middle of the view, at its natural size (800 at most on its
   * longer side), as a pasted or dropped one does. A host that keeps no assets refuses it.
   */
  const insertPicture = useCallback(async () => {
    try {
      const path = await host.pick(t('pickPicture'), PICTURE_EXTENSIONS)
      if (!path) return
      const { bytes } = await host.files.read(path)
      const name = path.slice(path.lastIndexOf('/') + 1)
      const mime = pictureMime({ type: '', name }) ?? 'application/octet-stream'
      const view = canvas.current?.view()
      const centre = view ? { x: view.x + view.width / view.zoom / 2, y: view.y + view.height / view.zoom / 2 } : null
      const answer = await latest.current.run('image.insert', await pictureParams(keepPicture, new Uint8Array(bytes), mime, name, name, centre))
      const made = answer ? (JSON.parse(answer) as { id?: string }).id : undefined
      const created = made ? [made] : []
      await sync?.pull(created)
      if (created.length) onSelection(created)
    } catch (error) {
      if (error instanceof PicturesUnavailable) toast('error', t('picturesUnavailable'), t('picturesUnavailableHint'))
      else toast('error', t('pictureFailed'), message(error))
    }
  }, [host, keepPicture, onSelection, sync, t])

  // The Shape button shows the shape the tool draws next.
  const tools = useMemo<RailTool[]>(() => TOOLS.map((item) => ({ id: item.id, label: t(item.label), icon: item.id === 'shape' ? shapeIcon(shapeKind) : item.icon, shortcut: item.shortcut, group: item.group })), [shapeKind, t])
  const activeTool = tool
  /** A tool the host allows: from the rail, a letter, or the canvas after a gesture. */
  const chooseTool = useCallback(
    (next: Tool) => {
      if (ui.state(`tool:${next}`).denied) return
      setTool(next)
    },
    [ui],
  )
  // The picker closes once another tool is in hand (a letter, the canvas after a gesture).
  useEffect(() => {
    if (tool !== 'shape') setPicker(false)
  }, [tool])
  const selectRail = useCallback(
    (id: string) => {
      if (id === 'image') {
        void insertPicture()
        return
      }
      if (id === 'card') {
        void insertCard()
        return
      }
      if (id === 'link') {
        setLinkDialog({ id: null, url: 'https://', title: '' })
        return
      }
      // The Shape button picks the shape tool (the shape used last) and opens or closes the picker.
      if (id === 'shape') {
        setTool('shape')
        setPicker((open) => !open)
      } else setTool(id as Tool)
    },
    [insertCard, insertPicture],
  )
  railRow.current = (id: string) => {
    if (ui.state(`tool:${id}`).denied) return
    selectRail(id)
    canvasApi.current?.focus()
  }
  /** A shape from the picker: the shape tool draws it next, the picker closes and the keys go to the canvas again. */
  const pickShape = useCallback(
    (shape: string) => {
      if (ui.state('tool:shape').denied) return
      setShapeKind(shape)
      setTool('shape')
      setPicker(false)
      canvasApi.current?.focus()
    },
    [ui],
  )
  const closePicker = useCallback(() => setPicker(false), [])

  // The style panel styles the selection, or what the active drawing tool makes next.
  const selectionKey = selection.join(',')
  const styleTarget = useMemo<StyleTarget | null>(() => {
    if (tool === 'select') return selectionKey ? { ids: selectionKey.split(',') } : null
    switch (tool) {
      case 'shape':
        return { kind: 'shape', defaults: drawStyle }
      case 'note':
        return { kind: 'shape', shapeStyle: 'sticky', defaults: drawStyle }
      case 'text':
        return { kind: 'text', defaults: drawStyle }
      case 'connector':
        return { kind: 'connector', defaults: drawStyle }
      case 'pen':
        return { kind: 'stroke', defaults: drawStyle }
      case 'highlight':
        return { kind: 'stroke', defaults: highlightStyle }
      default:
        return null
    }
  }, [drawStyle, highlightStyle, selectionKey, tool])
  const applyStyle = useCallback(
    (style: Style) => {
      if (styleTarget && 'ids' in styleTarget) void editor.run('element.style', { ids: [...styleTarget.ids], style: styleParams(style) })
      else if (tool === 'highlight') setHighlightStyle((now) => ({ ...now, ...style }))
      else setDrawStyle((now) => ({ ...now, ...style }))
    },
    [editor, styleTarget, tool],
  )

  // What the panel is for (its sections and their order) and its first line.
  const styleContext = useMemo<StyleContext>(() => {
    if (!styleTarget) return 'other'
    if (!('ids' in styleTarget)) {
      if (styleTarget.kind === 'shape') return styleTarget.shapeStyle === 'sticky' ? 'note' : 'shape'
      return styleTarget.kind === 'text' || styleTarget.kind === 'connector' || styleTarget.kind === 'stroke' ? styleTarget.kind : 'other'
    }
    const kinds = new Set(
      styleTarget.ids.map((id): StyleContext => {
        const element = sync?.view.elements.get(id)
        if (element?.kind === 'shape') return element.shapeStyle === 'sticky' ? 'note' : 'shape'
        return element?.kind === 'text' || element?.kind === 'connector' || element?.kind === 'stroke' ? element.kind : 'other'
      }),
    )
    return kinds.size === 1 ? [...kinds][0] : 'other'
    // The view changes in place; `change.revision` says when.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [change.revision, styleTarget, sync])
  const locale = host.init.locale
  const styleHeading = !styleTarget
    ? t('styleNothing')
    : 'ids' in styleTarget
      ? counted(t, locale, styleContext === 'other' ? 'elementCount' : `styleCount.${styleContext}`, styleTarget.ids.length)
      : t(`styleNext.${tool}`)

  // The panels below read the selected elements from the page's view, which a pull fills after the
  // engine's revision moved: once a pull changed a selected element, they read it again (else the
  // Shape section would show the type from before an undo until something else drew the editor).
  const [selectedChanged, setSelectedChanged] = useState(0)
  useEffect(() => {
    if (!sync) return undefined
    const stop = sync.subscribe((changed) => {
      if (selectionRef.current.some((id) => changed.has(id))) setSelectedChanged((n) => n + 1)
    })
    return () => void stop()
  }, [selectionRef, sync])

  // The engine's shape library (`shape.previews`), asked for once when the board opened.
  const previews = useMemo(() => (sync && isPreviews(sync.previews) ? sync.previews : null), [sync])
  // Selected plain or flow-chart shapes, none locked, can take another shape from the library.
  const shapeChoice = useStable(useMemo<ShapeChoice | null>(() => {
    if (!sync || !previews || readOnly || tool !== 'select' || !selection.length) return null
    const types = new Set<string>()
    for (const id of selection) {
      const element = sync.view.elements.get(id)
      if (!element || element.kind !== 'shape' || element.locked) return null
      if (element.shapeStyle != null && element.shapeStyle !== 'default' && element.shapeStyle !== 'flowNode') return null
      types.add(element.shapeKind ?? 'rectangle')
    }
    const groups = previews.groups.map((group) => ({ id: group.id, shapes: group.shapes.map(({ shape }) => shape) }))
    return { groups, value: types.size === 1 ? [...types][0] : null }
    // The view changes in place; `change.revision` says when.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [change.revision, previews, readOnly, selectedChanged, selection, sync, tool]))
  /**
   * Another shape for the selected shapes: one `element.set` per shape (the engine has no
   * command that sets `shapeKind` on several elements at once, so several shapes are as many undo
   * steps); the keys go to the canvas again.
   */
  const changeShape = useCallback(
    async (shape: string) => {
      const ids = selectionRef.current.filter(id => {
        const element = sync?.view.elements.get(id)
        return element?.kind === 'shape' && (element.shapeKind ?? 'rectangle') !== shape
      })
      if (!ids.length) return
      const key = boardScope(sync?.view, state?.page ?? null, 'element.style', { ids })
      await withObjectLease(host, key, async () => {
        for (const id of ids) await editor.run('element.set', { id, set: { shapeKind: shape } })
        canvasApi.current?.focus()
      })
    },
    [editor, host, selectionRef, state?.page, sync],
  )
  const onShape = useCallback((shape: string) => void changeShape(shape), [changeShape])
  /**
   * A picker cell dragged over the page: the canvas previews it and makes the shape where it is let
   * go, selected; the picker closes and, unless the tool is locked, the tool goes back to Select.
   */
  const dragShape = useCallback((drag: ShapeDrag) => {
    canvasApi.current?.libraryDrag(drag)
    if (drag.phase !== 'drop') return
    setPicker(false)
    if (!toolLock) setTool('select')
  }, [toolLock])

  // A single selected mind-map node gets its map's controls in the panel.
  const mindNode = useStable(useMemo<MindNodeState | null>(() => {
    if (!sync || readOnly || selection.length !== 1) return null
    const id = selection[0]
    const graph = graphOf(sync.view, id)
    const element = sync.view.elements.get(id)
    if (!graph || !element || element.locked) return null
    return { id, root: graph.root === id, direction: graph.direction, collapsed: element.mindMapCollapsed, branches: graph.map.children.get(id)?.length ?? 0 }
    // The view changes in place; `change.revision` says when.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [change.revision, readOnly, selectedChanged, selection, sync]))
  // A single selected card gets its target and caption in the panel.
  const cardState = useStable(useMemo<CardState | null>(() => {
    if (!sync || readOnly || selection.length !== 1) return null
    const element = sync.view.elements.get(selection[0])
    if (element?.kind !== 'card' || !element.card || element.locked) return null
    return { id: element.id, ...element.card }
    // The view changes in place; `change.revision` says when.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [change.revision, readOnly, selectedChanged, selection, sync]))
  // Whether the selected card's file is there, as the host says: asked when the card is selected and after
  // each change, since the file may be back or the card point elsewhere. A host that cannot tell says nothing.
  // It looks in the workspace. A board outside it, or not saved yet, whose links the host does not keep
  // (`links`), names a file beside itself that the host does not see: nothing is known of that one.
  const inWorkspace = host.init.capabilities.includes('links')
  const cardFile = inWorkspace && cardState?.path && cardState.kind !== 'link' ? workspacePath(host.init.document.path, cardState.path) : null
  const [missingFile, setMissingFile] = useState<string | null>(null)
  const cardMissing = cardFile != null && missingFile === cardFile
  // An answer is of the card it was asked for: selected again, the card is asked for again.
  useEffect(() => () => setMissingFile(null), [cardFile])
  useEffect(() => {
    if (!cardFile) return
    let current = true
    void host
      .describeFile(cardFile)
      .then((file) => {
        if (current) setMissingFile(file?.exists === false ? cardFile : null)
      })
      .catch(() => {
        if (current) setMissingFile(null)
      })
    return () => {
      current = false
    }
  }, [cardFile, change.revision, host])
  const retarget = useCallback(async () => {
    if (!cardState) return
    if (cardState.kind === 'link') {
      setLinkDialog({ id: cardState.id, url: cardState.url ?? 'https://', title: cardState.title ?? '' })
      return
    }
    try {
      const target = await pickTarget()
      if (target) await runOnFile('card.setTarget', { id: cardState.id, file: target.file }, target.picked)
    } catch (error) {
      toast('error', t('cardFailed'), message(error))
    }
  }, [cardState, pickTarget, runOnFile, t])

  // Presets, in the middle of the view.
  const [presets, setPresets] = useState(false)
  const shortcuts = useMemo(() => boardShortcuts(t), [t])
  const insertPreset = useCallback(
    (preset: string) => {
      setPresets(false)
      const view = canvas.current?.view()
      const at = view ? [view.x + view.width / view.zoom / 2, view.y + view.height / view.zoom / 2] : undefined
      void place('diagram.addPreset', { preset, ...(at ? { at } : {}) }, true)
    },
    [place],
  )

  // From text: the preview is the engine's (`diagram.getPreview`, the import on a scratch board);
  // Insert places the result as one `diagram.import` in free space nearest the middle of the view
  // (so it covers nothing already there; the preview's box, centred on the origin, is its size and
  // where `at` puts it), scrolls the view so it is whole in it, selects it (a flow chart's outermost
  // elements, a mind map's nodes) and gives the keys back to the canvas.
  const previewText = useCallback(async (format: TextFormat, text: string): Promise<TextPreview> => {
    const open = latest.current.doc
    if (!open) throw new Error(t('opening'))
    return JSON.parse(await open.execute('diagram.getPreview', { format, text })) as TextPreview
  }, [t])
  const insertText = useCallback(
    async (format: TextFormat, text: string) => {
      const area = (await previewText(format, text)).area
      const spot = canvasApi.current?.freeSpot({ w: area.width, h: area.height })
      // The preview's area is where `at` [0, 0] puts the result: its middle moves to the spot.
      const at = spot ? [spot.x - (area.x + area.width / 2), spot.y - (area.y + area.height / 2)] : undefined
      const answer = await latest.current.run('diagram.import', { format, text, ...(at ? { at } : {}) })
      if (!answer) throw new Error(t('fromTextFailed'))
      const made = JSON.parse(answer) as { created?: string[]; nodes?: string[] | Record<string, string>; area?: { x: number; y: number; width: number; height: number } }
      const created = made.created ?? []
      await sync?.pull(created)
      const all = new Set(created)
      const picked = format === 'outline' && Array.isArray(made.nodes) ? made.nodes : created.filter((id) => !all.has(sync?.view.elements.get(id)?.parent ?? ''))
      setFromText(false)
      const placed = made.area
      if (placed && [placed.x, placed.y, placed.width, placed.height].every(Number.isFinite)) {
        canvasApi.current?.reveal({ x0: placed.x, y0: placed.y, x1: placed.x + placed.width, y1: placed.y + placed.height })
      }
      if (picked.length) onSelection(picked)
      canvasApi.current?.focus()
    },
    [onSelection, previewText, sync, t],
  )
  const closeFromText = useCallback(() => {
    setFromText(false)
    canvasApi.current?.focus()
  }, [])

  // Export (KitCommon CM-F): the SDK's dialog over `file.export`, opened by the top bar's button,
  // File ▸ Export… and Mod+Shift+E. Its scopes are the shown page and, with one frame selected,
  // that frame and what is in it (offered first); the file is named after the board, and a frame's
  // after the board and the frame's title.
  const exportFrame = useMemo(() => {
    const element = sync && selection.length === 1 ? sync.view.elements.get(selection[0]) : null
    return element?.kind === 'frame' ? { id: element.id, title: element.text } : null
    // The view changes in place; `change.revision` says when.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [change.revision, selectedChanged, selection, sync])
  const shownPage = state?.page ?? null
  const pageNumber = state ? state.pages.findIndex((page) => page.id === shownPage) + 1 : 0
  const exportOptions = useMemo<ExportOptions>(() => {
    const frameTitle = exportFrame ? exportFrame.title || t('frame') : null
    const stem = (host.init.document.name || 'Board').replace(/\.[^.]+$/, '')
    return {
      scopes: [
        { id: 'page', label: t('exportPage'), params: () => (pageNumber > 0 ? { pages: String(pageNumber) } : {}) },
        { id: 'frame', label: frameTitle ?? t('frame'), disabled: !exportFrame, params: () => (exportFrame ? { ...(pageNumber > 0 ? { pages: String(pageNumber) } : {}), frame: exportFrame.id } : {}) },
      ],
      defaultScope: () => (exportFrame ? 'frame' : 'page'),
      // The scope supplies the frame id. The scale row follows file.export's limits.
      fields: { frame: null, scale: { label: t('exportScale'), min: 0.1, max: 8 }, background: { label: t('exportBackground') }, fit: { label: t('exportFit') } },
      baseName: (_value, scope) => (scope === 'frame' && frameTitle ? `${stem} - ${frameTitle}` : stem).replace(/[\\/:*?"<>|]/g, '_').trim() || 'board',
    }
  }, [exportFrame, host, pageNumber, t])

  const grow = useCallback((sibling: boolean) => {
    if (mindNode) canvasApi.current?.grow(mindNode.id, sibling)
  }, [mindNode])

  // The minimap is the engine's raster in the board's color scheme (a view concern: never saved);
  // a new scheme is a new callback, so the minimap draws itself again.
  const render = useCallback(
    (x: number, y: number, scale: number, width: number, height: number) => {
      const open = latest.current.doc
      return open ? open.invoke<Uint8Array>('renderScheme', scheme, x, y, scale, width, height) : Promise.resolve(new Uint8Array())
    },
    // A new `render` draws the minimap again: the scheme changed, or the engine took picture bytes or a font.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [scheme, picturesGiven],
  )

  // The page tabs, kept while the pages' ids and names stay (the board's other changes do not draw them again).
  const pages = useStable(state?.pages ?? [])
  const focusCanvas = useCallback(() => canvasApi.current?.focus(), [])
  // A key pressed while nothing holds the keyboard (a closed dialog, a panel control that let go of
  // it) goes to the canvas, and so does the clipboard event of Cmd/Ctrl+C, X or V.
  const keyboardHome = useCallback(() => canvasApi.current?.element() ?? null, [])

  // The frame's rail, actions and panel, kept as the same elements between changes of the
  // board, so a commit does not render them again (the commit budget).
  const rail = useMemo(() => (readOnly ? null : <ToolRail tools={tools} active={activeTool} onSelect={selectRail} />), [activeTool, readOnly, selectRail, tools])
  // The editor's own menu rows (menus.ts): what the keys, the rail and the canvas menu do, the
  // dialogs, the stacking order on the selection, the frame's zoom, the view's toggles and the
  // document's theme. The keys go back to the canvas after each (a menu took the focus).
  kitRow.current = (command: string) => {
    const name = command.slice('kit:'.length)
    const api = canvasApi.current
    const ids = selectionRef.current
    const order = ORDER_ROWS.find((item) => item.name === name)
    const insert = INSERT_TOOLS.find((item) => item.name === name)
    const documentRow = DOCUMENT_THEME_ROWS.find((item) => item.name === name)
    // Insert's Card and Picture run the rail's tools.
    const engineRow = INSERT_ENGINE_ROWS.find((item) => item.command === name)
    if (engineRow) return railRow.current(engineRow.rail)
    // Shape picks the shape tool with the shape used last and opens the picker beside the rail.
    if (insert?.rail === 'shape') {
      if (ui.state('tool:shape').denied) return
      setTool('shape')
      setPicker(true)
      return
    }
    if (insert) return railRow.current(insert.rail)
    if (order) {
      if (ids.length) void editor.run(order.name, { ids })
    } else if (documentRow) setDocumentTheme(documentRow.theme)
    else if (name.startsWith('view.zoom')) void editor.run(name)
    else
      switch (name) {
        case 'edit.cut':
          api?.cut()
          break
        case 'edit.copy':
          api?.copy()
          break
        case 'edit.paste':
          api?.paste()
          break
        case 'edit.selectAll':
          api?.selectAll()
          break
        case 'tool.link':
          railRow.current('link')
          return
        case 'diagram.fromText':
          setFromText(true)
          return
        case 'preset.open':
          setPresets(true)
          return
        case 'view.minimap':
          setMinimapShown((shown) => !shown)
          break
        case 'view.stylePanel':
          setPanelShown((shown) => !shown)
          break
      }
    api?.focus()
  }
  const panels = useMemo(() => {
    // A read-only board has nothing to style: no panel at all; View › Style panel hides it.
    if (readOnly || !panelShown) return null
    return (
      <KitElement id="panel:style">
        <Panel side="right" width={248} title={t('style')} className="board-style-dock" testId="board-style">
          <StylePanel target={styleTarget} context={styleContext} heading={styleHeading} onApply={applyStyle} shape={shapeChoice} onShape={onShape} />
          {mindNode ? <MindMapSection node={mindNode} onGrow={grow} /> : null}
          {cardState ? <CardSection card={cardState} missing={cardMissing} onRetarget={() => void retarget()} onCaption={() => canvasApi.current?.edit(cardState.id)} /> : null}
        </Panel>
      </KitElement>
    )
  }, [applyStyle, cardMissing, cardState, grow, mindNode, onShape, panelShown, readOnly, retarget, shapeChoice, styleContext, styleHeading, styleTarget, t])
  // The picker opens beside the rail's Shape button, 8px past the rail's edge.
  const pickerAnchor = picker && !readOnly ? document.querySelector('[data-kit-ui-id="tool:shape"]') : null
  const railEdge = pickerAnchor?.closest('.kui-tool-rail')?.getBoundingClientRect().right
  const pickerOffset = pickerAnchor && railEdge != null ? Math.max(0, railEdge - pickerAnchor.getBoundingClientRect().right) + 8 : 8

  return (
    <EditorFrame
      tabs={tabs}
      // Saves on its own a moment after the last change and when the page goes away (as every kit).
      autosave
      defaultTab={DEFAULT_TAB}
      canvas={canvas}
      zoom={zoom}
      rail={rail}
      exportOptions={exportOptions}
      commentOptions={commentOptions}
      ownKeys={manifest.ui.keys}
      shortcuts={shortcuts}
      panels={panels}
      onKeyDown={(event) => canvasApi.current?.keyDown(event.nativeEvent) ?? false}
      keyboardHome={keyboardHome}
      status={
        <span data-testid="board-status">
          {state ? summary(t, host.init.locale, state.elements, Math.max(1, state.pages.length)) : ''}
          {selection.length ? ` · ${t('selected', { count: selection.length })}` : ''}
        </span>
      }
    >
      <div className="board-body" data-testid="board-body">
        {sync && view.ready ? (
          <BoardCanvas
            sync={sync}
            page={state?.page ?? null}
            run={run}
            query={editor.query}
            tool={tool}
            shapeKind={shapeKind}
            drawStyle={drawStyle}
            highlightStyle={highlightStyle}
            onTool={chooseTool}
            toolLock={toolLock}
            onToolLock={toggleToolLock}
            readOnly={readOnly}
            selection={selection}
            onSelection={onSelection}
            onZoom={setZoom}
            area={state?.area ?? null}
            revision={change.revision}
            render={render}
            keepPicture={keepPicture}
            minimap={minimapShown}
            initialView={view.camera}
            onView={view.moved}
            canComment={canComment}
            onComment={newComment}
            place={placeRequest}
            t={t}
            handle={canvas}
            api={canvasApi}
          />
        ) : session.failure ? (
          <div className="kui-message" data-testid="board-failed">
            {t('openFailed')}: {session.failure}
          </div>
        ) : (
          <div className="kui-message kui-muted">{t('opening')}</div>
        )}
      </div>
      {state && state.pages.length ? <PageTabs pages={pages} shown={state.page} onDone={focusCanvas} /> : null}
      {linkDialog ? <LinkDialog initial={linkDialog} onDone={placeLink} onClose={() => setLinkDialog(null)} /> : null}
      {presets ? <PresetGallery onPick={insertPreset} onClose={() => setPresets(false)} /> : null}
      {fromText && !readOnly ? <FromTextDialog preview={previewText} onInsert={insertText} onClose={closeFromText} /> : null}
      {readOnly ? null : <ShapeLibrary previews={previews} active={tool === 'shape' ? shapeKind : null} anchor={pickerAnchor} offset={pickerOffset} open={pickerAnchor != null} onClose={closePicker} onPick={pickShape} onDrag={dragShape} />}
    </EditorFrame>
  )
}

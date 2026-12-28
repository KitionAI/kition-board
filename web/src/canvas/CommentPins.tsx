import { useEffect, useRef, useState, useSyncExternalStore, type PointerEvent as ReactPointerEvent, type RefObject } from 'react'
import { CommentMarker, useFrameComments, type CommentAnchor } from '@kition/base/editor'
import type { BoardSync } from '../board/sync'
import type { ElementLayer } from '../board/layer'
import type { Point } from '../board/geometry'
import { pinSpot } from '../board/comments'
import type { ViewportStore } from './Minimap'

/** New Comment asking for a place: answered with the point of the board pressed, or null (Escape, or the field closed). */
export type PlaceRequest = { hint: string; answer: (point: Point | null) => void }

type Props = {
  layer: RefObject<ElementLayer | null>
  store: ViewportStore
  sync: BoardSync
  page: string | null
  /** Changes when the board's elements changed (the canvas's redraw count). */
  revision: number
  /** New Comment asks for a place on the board. */
  place: PlaceRequest | null
}

/** A pin's size (Tessera's `CommentMarker`); pins on one spot step aside by this. */
const PIN = 24
/** How far the mark of a place being commented keeps out from its element (screen pixels). */
const PENDING_GAP = 4

/** The field of the panel's new thread, which takes the keyboard once its place is chosen. */
const focusComposer = () =>
  window.setTimeout(() => document.querySelector<HTMLTextAreaElement>('[data-testid$="-comments-panel-composer-input"]')?.focus({ preventScroll: true }), 0)

/**
 * The comment marks of the shown page (KitCommon CM-C8; comments-by-hand-1216, H2-H7):
 *
 * - a pin (Tessera's `CommentMarker`) for each open thread (the editor frame's, `comment.list`) at
 *   its anchor, its bottom-left corner on the spot: a point on its first element (the box's
 *   top-right corner without one), so it follows the element as it moves and is resized, or a
 *   point on the page. A resolved thread has none, unless the person selected it in the panel
 *   after it was resolved (resolving the selected thread takes its pin away, as
 *   `web/tests/comments.mjs` fixes); the selected thread's pin is drawn stronger.
 * - A press on a pin shows its thread beside the pin (`markers: 'kit'`, Tessera's popover, on the
 *   pin's right: not over the element it is about) and selects it in the panel; closing it lets go
 *   of the selection, so selecting it in the panel later goes to its place again.
 * - While a new comment is written its place stays marked: its elements outlined, or a pending pin
 *   at its point.
 * - New Comment with nothing selected asks for a place: a press on the board answers it, Escape
 *   cancels it (and the new comment with it); the pointer is a crosshair and a hint says so.
 */
export function CommentPins({ layer, store, sync, page, revision, place }: Props) {
  const comments = useFrameComments()
  const v = useSyncExternalStore(store.subscribe, store.get)
  const pending = (comments?.panelProps.newThread ?? null) as CommentAnchor | null
  const cancelNew = comments?.panelProps.onCancelNew
  // The new comment's field closed (sent or cancelled): a place still asked for is not any more.
  const writing = pending !== null
  const armed = useRef(place)
  armed.current = place
  const wasWriting = useRef(writing)
  useEffect(() => {
    if (wasWriting.current && !writing) armed.current?.answer(null)
    wasWriting.current = writing
  }, [writing])
  // Escape while a place is asked for cancels it, and the new comment with it.
  useEffect(() => {
    if (!place) return undefined
    const key = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return
      event.preventDefault()
      event.stopPropagation()
      place.answer(null)
      cancelNew?.()
    }
    window.addEventListener('keydown', key, true)
    return () => window.removeEventListener('keydown', key, true)
  }, [place, cancelNew])
  // The resolved thread the person selected (in the panel or by a pin), whose pin shows while it
  // stays selected and resolved.
  const selected = comments?.selected ?? null
  const selectedResolved = selected !== null && comments?.threads.find((thread) => thread.id === selected)?.resolved === true
  const [revealed, setRevealed] = useState<string | null>(null)
  const lastSelected = useRef(selected)
  useEffect(() => {
    if (lastSelected.current !== selected) {
      lastSelected.current = selected
      setRevealed(selected !== null && selectedResolved ? selected : null)
    } else if (!selectedResolved) setRevealed(null)
  }, [selected, selectedResolved])
  if (!comments || !v || !page) return null
  const onPage = (id: string) => sync.view.elements.has(id) && sync.view.pageOf(id)?.id === page && !sync.view.hidden.has(id)
  const box = (id: string) => layer.current?.worldBox(id) ?? null
  const taken = new Map<string, number>()
  const pins = comments.threads.flatMap((thread) => {
    if (thread.resolved && thread.id !== revealed) return []
    const spot = pinSpot(thread.anchor, page, onPage, box)
    if (!spot) return []
    const x = (spot.x - v.x) * v.zoom
    const y = (spot.y - v.y) * v.zoom
    if (x < -PIN || y < 0 || x > v.width || y > v.height + PIN) return []
    const key = `${Math.round(x)},${Math.round(y)}`
    const stack = taken.get(key) ?? 0
    taken.set(key, stack + 1)
    return [{ thread: thread.id, x: x + stack * (PIN + 2), y }]
  })
  // The place of the comment being written: its elements on this page, or its point.
  const outlines = pending?.ids?.length
    ? pending.ids.flatMap((id) => {
        const found = onPage(id) ? box(id) : null
        return found ? [{ id, x: (found.x0 - v.x) * v.zoom - PENDING_GAP, y: (found.y0 - v.y) * v.zoom - PENDING_GAP, width: (found.x1 - found.x0) * v.zoom + 2 * PENDING_GAP, height: (found.y1 - found.y0) * v.zoom + 2 * PENDING_GAP }] : []
      })
    : []
  const pendingSpot = pending && !pending.ids?.length && pending.page === page && pending.point ? { x: (pending.point.x - v.x) * v.zoom, y: (pending.point.y - v.y) * v.zoom } : null
  // The thread beside its pin closed: it is not the selected one any more.
  const closed = (thread: string) => (open: boolean) => {
    if (!open && comments.selected === thread) comments.select(null)
  }
  const press = (event: ReactPointerEvent<HTMLDivElement>) => {
    const request = armed.current
    if (!request) return
    event.preventDefault()
    event.stopPropagation()
    const area = event.currentTarget.getBoundingClientRect()
    request.answer({ x: Math.round(v.x + (event.clientX - area.left) / v.zoom), y: Math.round(v.y + (event.clientY - area.top) / v.zoom) })
    focusComposer()
  }
  return (
    <>
      {pins.length || outlines.length || pendingSpot ? (
        <div className="board-comment-pins" data-testid="board-comment-pins" data-revision={revision}>
          {pins.map(({ thread, x, y }) => {
            const props = comments.markerProps(thread, { onThreadOpenChange: closed(thread) })
            return props ? (
              <span key={thread} className="board-comment-pin" data-thread={thread} style={{ left: x, top: y }} onPointerDown={(event) => event.stopPropagation()} onDoubleClick={(event) => event.stopPropagation()}>
                <CommentMarker {...props} />
              </span>
            ) : null
          })}
          {outlines.map((outline) => (
            <span key={outline.id} className="board-comment-pending board-comment-pending-element" data-testid="board-comment-pending" data-element={outline.id} style={{ left: outline.x, top: outline.y, width: outline.width, height: outline.height }} />
          ))}
          {pendingSpot ? <span className="board-comment-pending board-comment-pending-spot" data-testid="board-comment-pending" style={{ left: pendingSpot.x, top: pendingSpot.y }} /> : null}
        </div>
      ) : null}
      {place ? (
        <div className="board-comment-place" data-testid="board-comment-place" onPointerDown={press}>
          <span className="board-comment-place-hint">{place.hint}</span>
        </div>
      ) : null}
    </>
  )
}

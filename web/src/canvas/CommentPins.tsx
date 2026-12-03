import { useSyncExternalStore, type RefObject } from 'react'
import { CommentMarker, useFrameComments } from '@kition/sdk/editor'
import type { BoardSync } from '../board/sync'
import type { ElementLayer } from '../board/layer'
import { pinSpot } from '../board/comments'
import type { ViewportStore } from './Minimap'

type Props = {
  layer: RefObject<ElementLayer | null>
  store: ViewportStore
  sync: BoardSync
  page: string | null
  /** Changes when the board's elements changed (the canvas's redraw count). */
  revision: number
}

/** A pin's size (Tessera's `CommentMarker`); pins on one spot step aside by this. */
const PIN = 24

/**
 * The comment pins of the shown page (KitCommon CM-C8): Tessera's `CommentMarker` for each open
 * thread (the editor frame's, `comment.list`) at its anchor, its bottom-left corner on the spot:
 * a point on its first element (the box's top-right corner without one), so it follows the
 * element as it moves, or a point on the page. A press opens the thread in the comments panel.
 */
export function CommentPins({ layer, store, sync, page, revision }: Props) {
  const comments = useFrameComments()
  const v = useSyncExternalStore(store.subscribe, store.get)
  if (!comments || !v || !page || !comments.threads.length) return null
  const onPage = (id: string) => sync.view.elements.has(id) && sync.view.pageOf(id)?.id === page && !sync.view.hidden.has(id)
  const box = (id: string) => layer.current?.worldBox(id) ?? null
  const taken = new Map<string, number>()
  const pins = comments.threads.flatMap((thread) => {
    if (thread.resolved) return []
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
  if (!pins.length) return null
  return (
    <div className="board-comment-pins" data-testid="board-comment-pins" data-revision={revision}>
      {pins.map(({ thread, x, y }) => {
        const props = comments.markerProps(thread)
        return props ? (
          <span key={thread} className="board-comment-pin" data-thread={thread} style={{ left: x, top: y }} onPointerDown={(event) => event.stopPropagation()} onDoubleClick={(event) => event.stopPropagation()}>
            <CommentMarker {...props} />
          </span>
        ) : null
      })}
    </div>
  )
}

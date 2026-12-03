/**
 * Comment anchors on a board (the engine's `kition_board_model::comments`, KitCommon CM-C3): a
 * thread is on elements (`ids`, all on one page; `point` from the first element's top-left corner,
 * the box's top-right corner without one) or at a `point` on a `page`. Since the point is the
 * element's, a pin goes where its element goes.
 */
import type { Point, Rect } from './geometry'

/** What of a thread's anchor places it (the frame's threads hold their ids read-only). */
export type PinAnchor = { readonly ids?: readonly string[]; readonly page?: string; readonly point?: { readonly x: number; readonly y: number } }

/** Where a thread's pin is on `page` (board units), or null when it is not shown there. */
export function pinSpot(anchor: PinAnchor, page: string, onPage: (id: string) => boolean, box: (id: string) => Rect | null): Point | null {
  const point = anchor.point && Number.isFinite(anchor.point.x) && Number.isFinite(anchor.point.y) ? anchor.point : null
  if (anchor.ids?.length) {
    for (const id of anchor.ids) {
      if (!onPage(id)) continue
      const found = box(id)
      if (!found) continue
      return point ? { x: found.x0 + point.x, y: found.y0 + point.y } : { x: found.x1, y: found.y0 }
    }
    return null
  }
  if (anchor.page !== page) return null
  return point ? { x: point.x, y: point.y } : { x: 0, y: 0 }
}

/** The page a thread shows on: its first element's that is still there, else its own page. */
export function pinPage(anchor: PinAnchor, pageOf: (id: string) => string | null): string | null {
  if (anchor.ids?.length) {
    for (const id of anchor.ids) {
      const page = pageOf(id)
      if (page) return page
    }
    return null
  }
  return anchor.page ?? null
}

/** A short name of an element for a thread's place: its first line of text, at most 40 characters. */
export function elementLabel(text: string | undefined, fallback: string): string {
  const line = (text ?? '').split('\n').map((part) => part.trim()).find(Boolean) ?? ''
  if (!line) return fallback
  const chars = [...line]
  return chars.length > 40 ? `${chars.slice(0, 39).join('')}…` : line
}

/**
 * Resize one element by a handle: a rotated box resizes in its own frame, its opposite handle kept
 * where it is on the board (no snapping to the page's axes); an unrotated one snaps the dragged edges
 * within 8 screen pixels to the boxes near it (Cmd or Ctrl: no snapping). Shift keeps the aspect;
 * Alt resizes from the centre (the centre stays, the opposite side moves as far the other way),
 * and the two combine. Dragged past the opposite side, the box flips
 * over it and the cursor turns with it. The fragment is scaled as a preview, the selection overlay drawn on the new box, and the
 * release runs one `element.resize`. Held at the canvas's edge, the view scrolls.
 *
 * A text's left or right handle (`text`) sets its width: an auto-width text becomes a
 * fixed-width one that wraps there. The box stored is the new width and `text.height` (one line for
 * a text that sized itself, else its stored height); the engine makes the box as tall as the
 * wrapped lines. The text is not stretched while the handle moves: only the new box is shown.
 */
import type { Rect } from '../../board/geometry'
import { flippedHandle, handleCursor, resizedRotated } from '../../board/resize'
import { resizeSnap, type Handle } from '../../board/snap'
import { SNAP_THRESHOLD, type Gesture, type GestureContext } from './types'

export function downResize(_ctx: GestureContext, id: string, handle: Handle, box: Rect, rotation: number, text?: { height: number }): Gesture {
  let current = box
  let cursor = handleCursor(handle, rotation)
  return {
    type: 'resize',
    leaseIds: [id],
    threshold: true,
    get cursor() {
      return cursor
    },
    edgeScroll: true,
    move(ctx, input) {
      const z = ctx.view().zoom
      const layer = ctx.layer()
      const snapped = input.command || rotation ? { point: input.p, guides: [] } : resizeSnap(handle, input.p, box, (layer?.query(box) ?? []).filter((item) => item !== id).flatMap((item) => layer?.worldBox(item) ?? []), SNAP_THRESHOLD / z)
      const next = resizedRotated(box, rotation, handle, snapped.point, input.shift && !text, input.alt)
      current = next.box
      cursor = handleCursor(flippedHandle(handle, next.flipX, next.flipY), rotation)
      if (text) {
        ctx.setPreview({ type: 'resize', box: current, rotation })
        ctx.setGuides(snapped.guides)
        return
      }
      const sx = (current.x1 - current.x0) / Math.max(1e-6, box.x1 - box.x0)
      const sy = (current.y1 - current.y0) / Math.max(1e-6, box.y1 - box.y0)
      ctx.setOverrides(new Map([[id, { dx: current.x0 - box.x0, dy: current.y0 - box.y0, sx, sy }]]))
      ctx.setHidden(ctx.sync.view.connectorsOf(new Set([id])))
      ctx.setPreview({ type: 'resize', box: current, rotation })
      ctx.setGuides(snapped.guides)
    },
    up(ctx, _input, dragged) {
      if (!dragged || current.x1 - current.x0 < 1 || current.y1 - current.y0 < 1) {
        ctx.clearPreview()
        return
      }
      const y1 = text ? current.y0 + text.height : current.y1
      void ctx.commit('element.resize', { id, frame: { x: current.x0, y: current.y0, width: current.x1 - current.x0, height: y1 - current.y0 } }, ctx.clearPreview)
    },
    cancel() {},
  }
}

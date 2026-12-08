/**
 * Pen and highlighter: the stroke drawn as the pointer goes, in the colour, width and opacity the
 * engine will draw it with; one stroke.add on release. A click without a drag leaves a
 * dot: a stroke as long as a hair, which its round ends draw as a dot as wide as the line.
 */
import { distance, type Point } from '../../board/geometry'
import { simplifyStroke } from '../../board/freehand'
import { styleFor, styleParams } from '../../board/style'
import type { Gesture, GestureContext, PointerInput } from './types'

/** How long a dot's stroke is (board units): too short to see, so its round ends draw a dot. */
export const DOT_LENGTH = 0.05

export function downPen(ctx: GestureContext, input: PointerInput, highlight: boolean): Gesture {
  const points: Point[] = [input.p]
  const style = styleFor('stroke', highlight ? ctx.highlightStyle() : ctx.drawStyle())
  const look = ctx.strokeLook(style)
  const show = () => ctx.setDraft({ type: 'pen', points: [...points], highlight, ...look })
  return {
    type: 'pen',
    threshold: false,
    cursor: null,
    move(ctx, input) {
      const last = points[points.length - 1]
      if (!last || distance(last, input.p) >= 1.5 / ctx.view().zoom) {
        points.push(input.p)
        show()
      }
    },
    up(ctx) {
      const first = points[0]
      if (!first) {
        ctx.setDraft(null)
        return
      }
      let line = points.length < 2 ? [] : simplifyStroke(points, Math.max(0.5, 1.25 / ctx.view().zoom))
      if (line.length < 2) line = [first, { x: first.x + DOT_LENGTH, y: first.y }]
      // What was drawn stays until the engine's stroke is shown.
      ctx.setDraft({ type: 'pen', points: line, highlight, ...look })
      const params: Record<string, unknown> = { points: line.map((q) => [q.x, q.y]) }
      if (Object.keys(style).length) params.style = styleParams(style)
      void ctx.commit('stroke.add', params, () => ctx.setDraft(null))
    },
    cancel() {},
  }
}

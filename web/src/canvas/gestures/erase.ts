/**
 * Eraser: it erases ink only, the pen's and the highlighter's strokes; shapes, texts, connectors, frames, groups and pictures under it are left alone and do not
 * fade. The unlocked strokes the pointer passes fade at once and are deleted together on release
 * (one element.delete, one undo step); Escape shows them again. The canvas draws the eraser as a
 * round cursor (`BoardCanvas`, `board-eraser-ring`).
 */
import type { Gesture, GestureContext, PointerInput } from './types'

export function downErase(ctx: GestureContext, input: PointerInput): Gesture {
  const ids = new Set<string>()
  const at = (ctx: GestureContext, clientX: number, clientY: number) => {
    // Every stroke painted there not taken yet, also one under a shape (a faded one is still painted).
    const hits = ctx.elementsAt(clientX, clientY).filter((id) => {
      const element = ctx.sync.view.elements.get(id)
      return !ids.has(id) && element?.kind === 'stroke' && !element.locked
    })
    if (!hits.length) return
    for (const id of hits) ids.add(id)
    ctx.setFaded([...ids])
  }
  at(ctx, input.clientX, input.clientY)
  return {
    type: 'erase',
    threshold: false,
    cursor: null,
    move(ctx, input) {
      // Every coalesced point, so a quick stroke does not skip a thin line.
      for (const sample of input.native.getCoalescedEvents?.() ?? [input.native]) at(ctx, sample.clientX, sample.clientY)
    },
    up(ctx) {
      if (!ids.size) return
      ctx.select(ctx.selection().filter((id) => !ids.has(id)))
      void ctx.commit('element.delete', { ids: [...ids] }, ctx.clearPreview)
    },
    cancel() {},
  }
}

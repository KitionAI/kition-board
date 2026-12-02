/**
 * Eraser: it erases ink only, the pen's and the highlighter's strokes; shapes, texts, connectors, frames, groups and pictures under it are left alone and do not
 * fade. The unlocked strokes the pointer passes fade at once and are deleted together on release
 * (one element.delete, one undo step); Escape shows them again. The canvas draws the eraser as a
 * round cursor (`BoardCanvas`, `board-eraser-ring`).
 */
import { GestureHold } from './hold'
import type { Gesture, GestureContext, PointerInput } from './types'

export function downErase(ctx: GestureContext, input: PointerInput): Gesture {
  const ids = new Set<string>()
  const grants: GestureHold[] = []
  let cancelled = false
  const stop = () => {
    cancelled = true
    for (const grant of grants) grant.close()
    ctx.setFaded([])
  }
  const at = (ctx: GestureContext, clientX: number, clientY: number) => {
    // Every stroke painted there not taken yet, also one under a shape (a faded one is still painted).
    const hits = ctx.elementsAt(clientX, clientY).filter((id) => {
      const element = ctx.sync.view.elements.get(id)
      return !ids.has(id) && element?.kind === 'stroke' && !element.locked
    })
    if (cancelled || !hits.length) return
    for (const id of hits) ids.add(id)
    if (!ctx.coordinated) { ctx.setFaded([...ids]); return }
    const held = new GestureHold(ctx, hits)
    grants.push(held)
    void held.granted().then(granted => {
      if (!granted) stop()
      else if (!cancelled) ctx.setFaded([...ids])
    })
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
    async up(ctx) {
      try {
        if (grants.length && !(await Promise.all(grants.map(g => g.granted()))).every(Boolean)) return
        if (!cancelled && ids.size) await ctx.commit('element.delete', { ids: [...ids] }, ctx.clearPreview)
      } finally { stop() }
    },
    cancel: stop,
  }
}

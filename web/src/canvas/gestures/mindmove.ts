/**
 * Dragging a mind-map node. A node's place is the map's
 * layout, so a drag does not move it freely: the node and everything below it follow the pointer
 * (the branch into it hidden), drawn over the other nodes, and the drop indicator shows where it would go: onto another node
 * (its outline: the node becomes that node's last child) or between two children of a node (a line
 * across their column: it takes that place among them). Let go there, one `mindmap.move` puts it
 * there and the map is laid out again (one undo step); let go anywhere else, or where it already
 * is, nothing changes and it goes back to its place. Escape cancels.
 *
 * The press selects the node at once, as a press on any element does (`move.ts`); a release
 * without a drag on a node of a selection of several narrows the selection to it. A map's root is
 * not dragged here: it carries its whole map (`move.ts`).
 */
import type { Override } from '../../board/layer'
import { below, dropAt, dropKeeps, graphOf, type MindDrop } from '../../board/mindmap'
import type { Gesture, GestureContext, PointerInput } from './types'

/** The press on mind-map node `node` (not a root) with the select tool; null when it is not one. */
export function downMindMove(ctx: GestureContext, input: PointerInput, node: string): Gesture | null {
  const view = ctx.sync.view
  const graph = graphOf(view, node)
  if (!graph || graph.root === node || view.elements.get(node)?.locked) return null
  const selection = [...ctx.selection()]
  const clicked = selection.includes(node) && selection.length > 1 ? [node] : null
  if (!selection.includes(node)) ctx.select([node])
  if (ctx.readOnly()) {
    if (clicked) ctx.select(clicked)
    return null
  }
  const subtree = new Set([node, ...below(graph, node)])
  const inner = graph.map.edges.filter((edge) => subtree.has(edge.child) && edge.child !== node).map((edge) => edge.connector)
  const into = graph.map.edges.find((edge) => edge.child === node)?.connector ?? null
  const moving = [...subtree, ...inner]
  const start = input.p
  let drop: MindDrop | null = null
  return {
    type: 'mindmove',
    leaseIds: moving,
    threshold: true,
    cursor: 'move',
    edgeScroll: true,
    move(ctx, input) {
      const dx = input.p.x - start.x
      const dy = input.p.y - start.y
      const overrides = new Map<string, Override>()
      for (const id of moving) overrides.set(id, { dx, dy })
      ctx.setOverrides(overrides)
      ctx.setRaised(moving)
      if (into) ctx.setHidden([into])
      ctx.setPreview({ type: 'move', dx, dy })
      drop = dropAt(ctx.sync.view, graph, node, input.p)
      ctx.setMindDrop(drop)
    },
    up(ctx, _input, dragged) {
      ctx.setMindDrop(null)
      if (!dragged) {
        ctx.clearPreview()
        if (clicked) ctx.select(clicked)
        return
      }
      if (!drop || dropKeeps(ctx.sync.view, graph, node, drop)) {
        ctx.clearPreview()
        return
      }
      // The sibling it goes before (none: last), among the new parent's children other than the node.
      const before = (graph.map.children.get(drop.parent) ?? []).filter((kid) => kid !== node)[drop.index]
      const params: Record<string, unknown> = { id: node, parent: drop.parent, ...(before ? { before } : {}) }
      if (drop.side) params.side = drop.side
      void ctx.commit('mindmap.move', params, ctx.clearPreview)
    },
    cancel(ctx) {
      ctx.setMindDrop(null)
    },
  }
}

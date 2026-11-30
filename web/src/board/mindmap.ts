/**
 * Mind maps as the page reads them (the engine's `crates/kdm/kdm-model/src/mindmap.rs`): nodes are
 * shapes with `shapeStyle: mind-node`; a connector bound from one node to another makes the second
 * the first's child (the first such parent in page order); a collapsed node that is not a root
 * hides what is below it. And where the quick controls of a selected node go.
 *
 * Ported from Kition's `packages/board-editor/src/lib/whiteboardMindMap.ts` and
 * `lib/whiteboardMindMapControls.ts`.
 */
import type { Point, Rect } from './geometry'
import type { BoardElement, BoardView } from './model'

export const isMindNode = (element: BoardElement | undefined): element is BoardElement => element?.kind === 'shape' && element.shapeStyle === 'mind-node'

export type Edge = { connector: string; parent: string; child: string }
export type Topology = { edges: Edge[]; parent: Map<string, string>; children: Map<string, string[]> }

/** The mind maps of the page holding `ids` (in page order). */
export function topology(view: BoardView, ids: readonly string[]): Topology {
  const out: Topology = { edges: [], parent: new Map(), children: new Map() }
  for (const id of ids) {
    const connector = view.elements.get(id)
    if (connector?.kind !== 'connector') continue
    const parent = connector.start?.binding?.target
    const child = connector.end?.binding?.target
    if (!parent || !child || parent === child || out.parent.has(child)) continue
    if (!isMindNode(view.elements.get(parent)) || !isMindNode(view.elements.get(child))) continue
    out.parent.set(child, parent)
    out.children.set(parent, [...(out.children.get(parent) ?? []), child])
    out.edges.push({ connector: id, parent, child })
  }
  return out
}

export function rootOf(map: Topology, id: string): string {
  let at = id
  const seen = new Set<string>()
  while (map.parent.has(at) && !seen.has(at)) {
    seen.add(at)
    at = map.parent.get(at)!
  }
  return at
}

/** What collapsed nodes hide on every page: their descendants and the branches to them. */
export function hiddenByCollapse(view: BoardView): Set<string> {
  const out = new Set<string>()
  for (const page of view.pages) {
    const map = topology(view, page.elements)
    const branches = new Map<string, Edge[]>()
    for (const edge of map.edges) branches.set(edge.parent, [...(branches.get(edge.parent) ?? []), edge])
    const roots = page.elements.filter((id) => isMindNode(view.elements.get(id)) && !map.parent.has(id))
    const stack: Array<[string, boolean]> = roots.map((id) => [id, false])
    const seen = new Set<string>()
    while (stack.length) {
      const [id, above] = stack.pop()!
      if (seen.has(id)) continue
      seen.add(id)
      if (above) out.add(id)
      const hides = above || (map.parent.has(id) && view.elements.get(id)?.mindMapCollapsed === true)
      for (const edge of branches.get(id) ?? []) {
        if (hides) out.add(edge.connector)
        stack.push([edge.child, hides])
      }
    }
  }
  return out
}

export type Direction = 'both' | 'right' | 'left' | 'down'
export type Growth = 'left' | 'right' | 'down'

/** One map around a node: its root, direction, and the node's place in it. */
export type MindGraph = { root: string; direction: Direction; map: Topology; nodes: string[] }

/** The map `node` is in (v1's `getWhiteboardMindMapGraph`), or null when it is no node. */
export function graphOf(view: BoardView, node: string): MindGraph | null {
  if (!isMindNode(view.elements.get(node))) return null
  const page = view.pageOf(node)
  if (!page) return null
  const map = topology(view, page.elements)
  const root = rootOf(map, node)
  const nodes: string[] = []
  const queue = [root]
  while (queue.length) {
    const id = queue.shift()!
    if (nodes.includes(id)) continue
    nodes.push(id)
    queue.push(...(map.children.get(id) ?? []))
  }
  const stored = view.elements.get(root)?.mindMapDirection as Direction | null
  return { root, direction: stored ?? inferDirection(view, root, nodes), map, nodes }
}

function centerOf(view: BoardView, id: string): Point | null {
  const element = view.elements.get(id)
  const box = element ? view.rect(element) : null
  return box ? { x: (box.x0 + box.x1) / 2, y: (box.y0 + box.y1) / 2 } : null
}

function inferDirection(view: BoardView, root: string, nodes: readonly string[]): Direction {
  const c = centerOf(view, root)
  const others = nodes.filter((id) => id !== root).flatMap((id) => centerOf(view, id) ?? [])
  if (!c || !others.length) return 'right'
  const left = others.filter((p) => p.x < c.x - 20).length
  const right = others.filter((p) => p.x > c.x + 20).length
  const below = others.filter((p) => p.y > c.y + 20).length
  if (left > 0 && right > 0) return 'both'
  if (below > Math.max(left, right)) return 'down'
  return left > right ? 'left' : 'right'
}

/** The side of the root a node's branch grows on (v1's `getWhiteboardMindMapBranchSide`). */
export function branchSide(view: BoardView, graph: MindGraph, id: string): 'left' | 'right' | null {
  if (id === graph.root) return null
  let first = id
  for (let steps = 0; graph.map.parent.has(first) && graph.map.parent.get(first) !== graph.root && steps < graph.nodes.length; steps += 1) first = graph.map.parent.get(first)!
  const stored = view.elements.get(first)?.mindMapBranchSide
  if (stored === 'left' || stored === 'right') return stored
  const a = centerOf(view, first)
  const r = centerOf(view, graph.root)
  return a && r ? (a.x < r.x ? 'left' : 'right') : null
}

/** How many nodes are below `id`. */
export function descendants(graph: MindGraph, id: string): number {
  let count = 0
  const queue = [...(graph.map.children.get(id) ?? [])]
  const seen = new Set<string>()
  while (queue.length) {
    const next = queue.shift()!
    if (seen.has(next)) continue
    seen.add(next)
    count += 1
    queue.push(...(graph.map.children.get(next) ?? []))
  }
  return count
}

export type QuickControl = { kind: 'add' | 'collapse' | 'expand'; center: Point; direction: Growth; count?: number }
export type ControlLane = { direction: Growth; edge: Point; controls: QuickControl[] }

const DIAMETER = 22
const GAP = 9
const LEAD = 10

/** The quick controls beside a selected node (v1's `getWhiteboardMindMapControlLanes`). */
export function controlLanes(view: BoardView, graph: MindGraph, id: string, box: Rect, zoom: number): ControlLane[] {
  const z = Math.max(0.1, zoom)
  const growth: Growth[] =
    id === graph.root && graph.direction === 'both' ? ['left', 'right'] : graph.direction === 'down' ? ['down'] : graph.direction === 'left' || graph.direction === 'right' ? [graph.direction] : [branchSide(view, graph, id) ?? 'right']
  const kids = graph.map.children.get(id)?.length ?? 0
  const isRoot = id === graph.root
  const collapsed = view.elements.get(id)?.mindMapCollapsed === true
  return growth.map((direction) => {
    const vector = direction === 'left' ? { x: -1, y: 0 } : direction === 'right' ? { x: 1, y: 0 } : { x: 0, y: 1 }
    const edge = direction === 'left' ? { x: box.x0, y: (box.y0 + box.y1) / 2 } : direction === 'right' ? { x: box.x1, y: (box.y0 + box.y1) / 2 } : { x: (box.x0 + box.x1) / 2, y: box.y1 }
    const along = (p: Point, by: number) => ({ x: p.x + vector.x * by, y: p.y + vector.y * by })
    const first = along(edge, (LEAD + DIAMETER / 2) / z)
    const controls: QuickControl[] = []
    if (!isRoot && kids > 0 && collapsed) controls.push({ kind: 'expand', center: first, direction, count: descendants(graph, id) })
    else if (!isRoot && kids > 0) controls.push({ kind: 'collapse', center: first, direction }, { kind: 'add', center: along(first, (DIAMETER + GAP) / z), direction })
    else controls.push({ kind: 'add', center: first, direction })
    return { direction, edge, controls }
  })
}

/** Whether `element` is a mind-map branch: a connector from one node to another (part of its map, not something to select on its own). */
export const isBranch = (view: BoardView, element: BoardElement | undefined): boolean =>
  element?.kind === 'connector' && isMindNode(view.elements.get(element.start?.binding?.target ?? '')) && isMindNode(view.elements.get(element.end?.binding?.target ?? ''))

/** The children the map shows below `id` (none under a collapsed node that is not the root). */
function shownKids(view: BoardView, graph: MindGraph, id: string): string[] {
  if (id !== graph.root && view.elements.get(id)?.mindMapCollapsed === true) return []
  return (graph.map.children.get(id) ?? []).filter((kid) => !view.hidden.has(kid))
}

/** Where a node grows (its children's side): left, right or down. */
function growthOf(view: BoardView, graph: MindGraph, id: string): Growth {
  if (graph.direction === 'down') return 'down'
  if (graph.direction === 'left' || graph.direction === 'right') return graph.direction
  return branchSide(view, graph, id) ?? 'right'
}

export type ArrowKey = 'ArrowLeft' | 'ArrowRight' | 'ArrowUp' | 'ArrowDown'

/**
 * The node an arrow key goes to from `id`, by the map's
 * direction: toward the root is the parent, away from it the shown child nearest across, and the
 * two other arrows the sibling before or after on the same side (by where they are drawn). The
 * root of a map growing both ways goes left or right to its nearest child on that side. Null: no
 * node that way.
 */
export function walk(view: BoardView, graph: MindGraph, id: string, key: ArrowKey): string | null {
  const here = centerOf(view, id)
  if (!here) return null
  const across = (p: Point, growth: Growth) => (growth === 'down' ? p.x : p.y)
  const nearest = (ids: readonly string[], growth: Growth) => {
    let best: { id: string; d: number } | null = null
    for (const kid of ids) {
      const c = centerOf(view, kid)
      const d = c ? Math.abs(across(c, growth) - across(here, growth)) : Infinity
      if (!best || d < best.d) best = { id: kid, d }
    }
    return best?.id ?? null
  }
  if (id === graph.root && graph.direction === 'both') {
    if (key !== 'ArrowLeft' && key !== 'ArrowRight') return null
    const side = key === 'ArrowLeft' ? 'left' : 'right'
    return nearest(
      shownKids(view, graph, id).filter((kid) => branchSide(view, graph, kid) === side),
      'right',
    )
  }
  const growth = growthOf(view, graph, id)
  const forward: ArrowKey = growth === 'down' ? 'ArrowDown' : growth === 'left' ? 'ArrowLeft' : 'ArrowRight'
  const back: ArrowKey = growth === 'down' ? 'ArrowUp' : growth === 'left' ? 'ArrowRight' : 'ArrowLeft'
  if (key === forward) return nearest(shownKids(view, graph, id), growth)
  const parent = graph.map.parent.get(id) ?? null
  if (key === back) return parent
  if (!parent) return null
  // The siblings on the same side, in the order they are drawn across.
  const side = parent === graph.root && graph.direction === 'both' ? branchSide(view, graph, id) : null
  const siblings = shownKids(view, graph, parent)
    .filter((kid) => side == null || branchSide(view, graph, kid) === side)
    .flatMap((kid) => {
      const c = centerOf(view, kid)
      return c ? [{ id: kid, at: across(c, growth) }] : []
    })
    .sort((a, b) => a.at - b.at)
  const at = siblings.findIndex((sibling) => sibling.id === id)
  if (at < 0) return null
  const before = growth === 'down' ? key === 'ArrowLeft' : key === 'ArrowUp'
  return siblings[before ? at - 1 : at + 1]?.id ?? null
}

/** Every node below `id` in its map. */
export function below(graph: MindGraph, id: string): string[] {
  const out: string[] = []
  const queue = [...(graph.map.children.get(id) ?? [])]
  while (queue.length) {
    const next = queue.shift()!
    if (out.includes(next) || next === id) continue
    out.push(next)
    queue.push(...(graph.map.children.get(next) ?? []))
  }
  return out
}

/**
 * What deleting `ids` deletes: a mind-map node goes with everything below it and the
 * branches into and below it, so no branch is left hanging and no child becomes a map of its own.
 */
export function withSubtrees(view: BoardView, ids: readonly string[]): string[] {
  const out = [...ids]
  for (const id of ids) {
    const graph = isMindNode(view.elements.get(id)) ? graphOf(view, id) : null
    if (!graph) continue
    const doomed = new Set([id, ...below(graph, id)])
    for (const node of doomed) if (!out.includes(node)) out.push(node)
    for (const edge of graph.map.edges) if (doomed.has(edge.child) && !out.includes(edge.connector)) out.push(edge.connector)
  }
  return out
}

/**
 * Where a dragged node would go: onto another node (the last of its children), or
 * between two children of a node (or before the first, after the last), or nowhere. `mark` is
 * where the drop indicator is drawn: the target node's box, or a line across the children's
 * column at the gap.
 */
export type MindDrop = { parent: string; index: number; side: 'left' | 'right' | null; kind: 'onto' | 'between'; mark: Rect }

/** Half the gap between two leaves of a map (the engine's `HORIZONTAL_LEAF_GAP` and node height): how far past the first and last child a drop still lands between. */
const DROP_REACH = 48

/** How far beside the children's column (along the way the map grows) a drop still lands between them. */
const COLUMN_REACH = 40

export function dropAt(view: BoardView, graph: MindGraph, node: string, p: Point): MindDrop | null {
  const moving = new Set([node, ...below(graph, node)])
  const boxOf = (id: string) => {
    const element = view.elements.get(id)
    return element ? view.rect(element) : null
  }
  const rootBox = boxOf(graph.root)
  const sideAt = (x: number): 'left' | 'right' | null => (graph.direction === 'both' && rootBox ? (x < (rootBox.x0 + rootBox.x1) / 2 ? 'left' : 'right') : null)
  const others = (parent: string) => (graph.map.children.get(parent) ?? []).filter((kid) => kid !== node)
  // Onto a node: inside its box.
  for (const id of graph.nodes) {
    if (moving.has(id) || view.hidden.has(id)) continue
    const box = boxOf(id)
    if (!box || p.x < box.x0 || p.x > box.x1 || p.y < box.y0 || p.y > box.y1) continue
    return { parent: id, index: others(id).length, side: id === graph.root ? sideAt(p.x) : null, kind: 'onto', mark: box }
  }
  // Between the children of a node: inside their column, from half a gap before the first to half a gap after the last.
  let best: { drop: MindDrop; d: number } | null = null
  for (const parent of graph.nodes) {
    if (moving.has(parent) || view.hidden.has(parent)) continue
    const all = others(parent)
    const groups: Array<{ side: 'left' | 'right' | null; kids: string[] }> =
      parent === graph.root && graph.direction === 'both'
        ? (['left', 'right'] as const).map((side) => ({ side, kids: all.filter((kid) => branchSide(view, graph, kid) === side) }))
        : [{ side: null, kids: all }]
    const growth = growthOf(view, graph, parent)
    for (const group of groups) {
      const shown = group.kids.filter((kid) => !view.hidden.has(kid)).flatMap((kid) => {
        const box = boxOf(kid)
        return box ? [{ id: kid, box }] : []
      })
      if (!shown.length) continue
      const down = growth === 'down'
      const a0 = (r: Rect) => (down ? r.y0 : r.x0)
      const a1 = (r: Rect) => (down ? r.y1 : r.x1)
      const c0 = (r: Rect) => (down ? r.x0 : r.y0)
      const c1 = (r: Rect) => (down ? r.x1 : r.y1)
      const pa = down ? p.y : p.x
      const pc = down ? p.x : p.y
      shown.sort((x, y) => c0(x.box) + c1(x.box) - c0(y.box) - c1(y.box))
      const lo = Math.min(...shown.map((kid) => a0(kid.box)))
      const hi = Math.max(...shown.map((kid) => a1(kid.box)))
      const first = shown[0].box
      const last = shown[shown.length - 1].box
      if (pa < lo - COLUMN_REACH || pa > hi + COLUMN_REACH || pc < c0(first) - DROP_REACH || pc > c1(last) + DROP_REACH) continue
      const slot = shown.filter((kid) => (c0(kid.box) + c1(kid.box)) / 2 < pc).length
      const next = shown[slot]
      const previous = shown[slot - 1]
      const index = next ? all.indexOf(next.id) : previous ? all.indexOf(previous.id) + 1 : all.length
      const at = previous && next ? (c1(previous.box) + c0(next.box)) / 2 : next ? c0(next.box) - DROP_REACH / 4 : c1(previous!.box) + DROP_REACH / 4
      const mark = down ? { x0: at, y0: lo, x1: at, y1: hi } : { x0: lo, y0: at, x1: hi, y1: at }
      const d = Math.abs(pa - (lo + hi) / 2)
      if (!best || d < best.d) best = { drop: { parent, index, side: group.side, kind: 'between', mark }, d }
    }
  }
  return best?.drop ?? null
}

/** Whether a drop leaves the node where it is (the same parent, place and side). */
export function dropKeeps(view: BoardView, graph: MindGraph, node: string, drop: MindDrop): boolean {
  const parent = graph.map.parent.get(node)
  if (parent !== drop.parent) return false
  const siblings = graph.map.children.get(parent) ?? []
  const at = siblings.indexOf(node)
  const side = parent === graph.root && graph.direction === 'both' ? branchSide(view, graph, node) : null
  return at === drop.index && (drop.side == null || side === drop.side)
}

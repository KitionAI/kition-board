import { kitLeases, type HostConnection, type KitLease, type KitLeases } from '@kition/base/editor'
import { graphOf } from './mindmap'
import { ROOT_ID, type BoardView } from './model'

type Scope = { type: 'page'; page: string } | { type: 'object'; page: string; id: string }
const object = (page: string, id: string) => JSON.stringify({ type: 'object', page, id })
const pageScope = (page: string) => JSON.stringify({ type: 'page', page })
const pagesOrder = object(ROOT_ID, 'order:pages')
const order = (page: string) => object(page, 'order:' + page)

export function parseScope(key: string): Scope | null {
  if (!key.startsWith('{')) return null
  try {
    const s = JSON.parse(key)
    return typeof s.page === 'string' && (s.type === 'page' || (s.type === 'object' && typeof s.id === 'string')) ? s : null
  } catch { return null }
}

function collides(left: string, right: string, view?: BoardView) {
  if (left === right || left === '*' || right === '*') return true
  const a = parseScope(left)
  const b = parseScope(right)
  if (!a || !b || a.page !== b.page) return false
  if (a.type === 'page' || b.type === 'page' || a.id === b.id) return true
  const ancestor = (child: string, parent: string) => {
    const visited = new Set<string>()
    let next = view?.elements.get(child)?.parent
    while (next && !visited.has(next)) {
      if (next === parent) return true
      visited.add(next)
      next = view?.elements.get(next)?.parent
    }
    return false
  }
  return ancestor(a.id, b.id) || ancestor(b.id, a.id)
}

const targetCommands = new Set([
  'element.set', 'edit.delete', 'element.move', 'element.resize', 'element.rotate', 'element.transform', 'element.reparent', 'element.style',
  'arrange.bringToFront', 'arrange.bringForward', 'arrange.sendBackward', 'arrange.sendToBack', 'element.lock', 'frame.fit', 'frame.add', 'connector.bind', 'connector.setWaypoints',
  'card.setTarget', 'image.setAlt', 'arrange.group', 'arrange.ungroup', 'arrange.align', 'arrange.distribute',
  'layout.stack', 'layout.apply', 'layout.mindmap', 'mindmap.addChild', 'mindmap.addSibling',
  'mindmap.collapse', 'mindmap.setDirection', 'mindmap.move', 'link.retarget',
])

/** Comment commands on a thread: they hold `thread:<id>` (taken with the `comment` permission). */
const threadCommands = new Set(['comment.reply', 'comment.edit', 'comment.resolve', 'comment.move', 'comment.delete'])

/** An id as an agent names it (`shape:…`, `page:…`, `thread:…`, `comment:…`), as its identity. */
const identity = (value: unknown): unknown =>
  typeof value === 'string' ? value.replace(/^(?:shape|page|thread|comment):/, '') : Array.isArray(value) ? value.map(identity) : value

/** The parameters of the ids an agent's step names, the step's lease reads (`boardScope`). */
const AGENT_ID_PARAMS = new Set(['page', 'id', 'ids', 'children', 'parent', 'connector', 'before'])

/**
 * An agent's step parameters with the ids it names (its typed ids, what it reads) as the identities
 * the editor and its leases name objects by; everything else as it is.
 */
export function agentParams(params: Record<string, unknown>): Record<string, unknown> {
  return Object.fromEntries(Object.entries(params).map(([key, value]) => [key, AGENT_ID_PARAMS.has(key) ? identity(value) : value]))
}

/** Resolve all existing targets before the first write. A compound key stays inside this editor. */
export function boardScope(view: BoardView | undefined, active: string | null, command: string, params: Record<string, unknown>): string | null {
  const page = typeof params.page === 'string' ? params.page : active
  if (command === 'page.activate') return null
  // A new thread is new: no lease. A thread's commands hold the thread, never the board's content.
  if (command.startsWith('comment.')) return threadCommands.has(command) && typeof params.id === 'string' ? `thread:${params.id}` : null
  const scopes = new Set<string>()
  if (command.startsWith('page.')) {
    if (command !== 'page.rename') scopes.add(pagesOrder)
    if (page && ['page.rename', 'page.move', 'page.delete'].includes(command)) scopes.add(pageScope(page))
  } else if (targetCommands.has(command) || (command === 'connector.setLabel' && params.labelPosition != null)) {
    const ids = new Set<string>()
    for (const value of [params.id, params.ids, params.children, params.parent, params.connector]) {
      for (const id of Array.isArray(value) ? value : [value]) if (typeof id === 'string') ids.add(id)
    }
    if (command === 'link.retarget' && typeof params.from === 'string') {
      for (const el of view?.elements.values() ?? []) {
        const path = el.card?.path
        if (path === params.from || path?.startsWith(params.from + '/')) ids.add(el.id)
      }
    }
    if (command.startsWith('mindmap.') || command === 'layout.mindmap') {
      for (const id of [...ids]) {
        const graph = view && graphOf(view, id)
        if (graph) for (const item of [...graph.nodes, ...graph.map.edges.map(e => e.connector)]) ids.add(item)
      }
    }
    if (page && command === 'layout.apply' && !ids.size) {
      for (const id of view?.page(page)?.elements ?? []) {
        const e = view?.elements.get(id)
        for (const target of [e?.start?.binding?.target, e?.end?.binding?.target]) if (target) ids.add(target)
      }
    }
    if (page && command === 'frame.add') scopes.add(order(page))
    for (const id of ids) {
      const owner = view?.pageOf(id)?.id ?? page
      if (!owner) continue
      // One compares a page scope with objects addressed through that page. A
      // frame/group is also a container for this comparison, even for a child
      // created since its holder started dragging.
      const container = view?.elements.get(id)
      if (container?.kind === 'group' || container?.kind === 'frame') scopes.add(pageScope(id))
      const seen = new Set<string>()
      let parent = container?.parent
      while (parent && !seen.has(parent)) {
        scopes.add(object(parent, id))
        seen.add(parent)
        parent = view?.elements.get(parent)?.parent
      }
      for (const child of view?.withDescendants(id) ?? [id]) {
        scopes.add(object(owner, child))
        if (command === 'edit.delete' && view?.elements.get(child)?.kind === 'frame') scopes.add(order(owner))
      }
      if (command.startsWith('arrange.bring') || command.startsWith('arrange.send')) scopes.add(order(owner))
    }
  } else if (page) {
    const createsFrame = (elements: unknown) => Array.isArray(elements) && elements.some(e => e?.kind === 'frame')
    const payload = params.payload as { elements?: unknown } | undefined
    const copiesFrame = command === 'edit.duplicate' && Array.isArray(params.ids) &&
      params.ids.some(id => view?.withDescendants(id).some(child => view.elements.get(child)?.kind === 'frame'))
    if ((command === 'element.add' && createsFrame(params.elements)) || (command === 'edit.paste' && createsFrame(payload?.elements)) ||
        copiesFrame || (command === 'diagram.addPreset' && params.preset !== 'mindmap') ||
        (command === 'diagram.import' && params.format === 'mermaid' && /^\s*subgraph\b/im.test(String(params.text)))) scopes.add(order(page))
  }
  const keys = [...scopes].sort()
  return keys.length > 1 ? JSON.stringify(keys) : keys[0] ?? null
}

/** The SDK takes one opaque key per command. Expand a Board selection into individual host
 * grants, and keep shared grants until the last local gesture or command finishes. */
export function installBoardLeases(host: HostConnection, view: () => BoardView | undefined) {
  const store = kitLeases(host)
  const { acquire, release } = store
  const parts = (key: string): string[] => key.startsWith('[') ? JSON.parse(key) : [key]
  const users = new Map<string, { lease: KitLease; count: number }>()
  let tail = Promise.resolve()
  function ordered<T>(fn: () => Promise<T>) {
    const next = tail.then(fn)
    tail = next.then(() => undefined, () => undefined)
    return next
  }
  async function drop(key: string) {
    const found = users.get(key)
    if (!found || --found.count > 0) return
    users.delete(key)
    await release(key)
  }
  const take: KitLeases['acquire'] = (key, options) => ordered(async () => {
    if (!key) return acquire(key, options)
    const granted: string[] = []
    try {
      for (const part of parts(key)) {
        const conflict = store.list().find(l => !l.holder.self && collides(part, l.scope, view()))
        const previous = users.get(part)
        if (previous && !conflict) {
          // A grant held since a drag passed its threshold or a nudge run began may have expired
          // while the connection was down, and someone else may hold it now: before the command
          // that writes, confirm it is still this session's, else ask again (L2). The SDK's
          // `reconfirm` would come back through this queue, so ask the host's store directly.
          const mine = store.list().some(l => l.holder.self && l.scope === part)
          const still = mine ? null : await acquire(part, options)
          if (still && !still.granted) {
            await Promise.all(granted.map(drop))
            return still
          }
          if (still?.lease) previous.lease = still.lease
          previous.count++
          granted.push(part)
          continue
        }
        const result = conflict ? { granted: false, reason: 'held', holder: conflict.holder } as const : await acquire(part, options)
        if (!result.granted) {
          await Promise.all(granted.map(drop))
          return result
        }
        if (result.lease) {
          users.set(part, { lease: result.lease, count: 1 })
          granted.push(part)
        }
      }
      return { granted: true, lease: users.get(granted[0])?.lease ?? null }
    } catch (err) {
      await Promise.all(granted.map(drop))
      throw err
    }
  })
  store.acquire = take
  store.release = key => ordered(async () => { for (const part of parts(key)) await drop(part) })
  return () => { store.acquire = acquire; store.release = release }
}

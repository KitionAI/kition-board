import { useSyncExternalStore, type RefObject } from 'react'
import { CollaborationOverlay, useKitEditor, usePresence, type CollaborationLocate, type KitPresenceRange } from '@kition/base/editor'
import type { BoardSync } from '../board/sync'
import type { ElementLayer } from '../board/layer'
import { parseScope } from '../board/leases'
import type { ViewportStore } from './Minimap'

type Props = {
  surface: RefObject<HTMLDivElement | null>
  layer: RefObject<ElementLayer | null>
  store: ViewportStore
  sync: BoardSync
  page: string | null
  selection: readonly string[]
  range: KitPresenceRange | null
}

export function Collaboration({ surface, layer, store, sync, page, selection, range }: Props) {
  const { host } = useKitEditor()
  const v = useSyncExternalStore(store.subscribe, store.get)
  usePresence(host, { selection: [...selection], caret: range?.focus ?? null, textRange: range, viewport: { page, x: v?.x, y: v?.y, zoom: v?.zoom } })
  const locate: CollaborationLocate = target => {
    const canvas = surface.current?.getBoundingClientRect()
    if (!canvas || !v) return null
    const local = (r: DOMRect) => ({ x: r.left - canvas.left, y: r.top - canvas.top, width: r.width, height: r.height })
    const scope = typeof target === 'string' ? parseScope(target) : null
    if (typeof target === 'string' && (target === page || target === 'board' || target === '*' ||
      scope && (scope.page === page || scope.page === 'board') && (scope.type === 'page' || scope.id.startsWith('order:')))) {
      return { x: 0, y: 0, width: canvas.width, height: canvas.height }
    }
    const id = typeof target === 'string' ? scope?.type === 'object' ? scope.id : scope?.page ?? target : 'object' in target ? target.object : target.focus.object
    if (sync.view.pageOf(id)?.id !== page || sync.view.hidden.has(id)) return null
    const box = layer.current?.worldBox(id)
    if (!box) return null
    const r = { x: (box.x0 - v.x) * v.zoom, y: (box.y0 - v.y) * v.zoom, width: (box.x1 - box.x0) * v.zoom, height: (box.y1 - box.y0) * v.zoom }
    if (r.x + r.width < 0 || r.x > canvas.width || r.y + r.height < 0 || r.y > canvas.height) return null
    if (typeof target === 'string') return r
    const from = 'anchor' in target ? target.anchor : target
    const to = 'focus' in target ? target.focus : target
    if (from.object !== to.object || from.field !== 'text' || to.field !== 'text') return null
    const text = sync.view.elements.get(id)?.text ?? ''
    const units = (n: number) => [...text].slice(0, n).join('').length
    const start = units(Math.min(from.offset, to.offset))
    const end = units(Math.max(from.offset, to.offset))
    const rects = []
    let offset = 0
    for (const span of layer.current?.node(id)?.querySelectorAll('text tspan') ?? []) {
      const node = span.firstChild
      if (!node || node.nodeType !== Node.TEXT_NODE || !node.textContent) continue
      const index = text.indexOf(node.textContent, offset)
      if (index < 0) continue
      offset = index + node.textContent.length
      if (offset < start || index > end) continue
      const piece = document.createRange()
      piece.setStart(node, Math.max(0, start - index))
      piece.setEnd(node, Math.min(end - index, offset - index))
      for (const rect of piece.getClientRects()) if (rect.height > 0) rects.push(local(rect))
    }
    if (rects.length) return start === end ? rects.slice(-1) : rects
    // Empty labels and low-detail fragments have no glyphs.
    const frame = sync.fragments.full.get(id)?.text
    if (!frame) return null
    return { x: r.x + frame.area.x0 * v.zoom, y: r.y + frame.area.y0 * v.zoom, width: 2, height: frame.lineHeight * v.zoom }
  }
  return <CollaborationOverlay locate={locate} />
}

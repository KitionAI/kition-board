/**
 * The shape library: every shape of `shapeType` in the library's four groups (basic, flowchart,
 * arrows, marks), with a search by name. The groups and each shape's picture are the engine's
 * (`shape.previews`: the renderer's own outline of each shape, asked for once when the board opens,
 * `board/sync.ts`), so the panel has no shape table or drawing of its own and cannot disagree with
 * the canvas. A click makes the shape the shape tool's; the rail's shape slot lights for it
 * (`railId`). A cell dragged out of the library and let go over the canvas makes that shape where
 * it was let go: the canvas previews the box while the
 * pointer is over it (`onDrag`).
 *
 * Folded (something is selected or a drawing tool is in hand, so the style sections
 * come first), the library is one row of the same cells in the groups' order, scrolled sideways,
 * without the search; its header's button opens it whole again until the selection or tool changes.
 *
 * The cells are Tessera's `Gallery` (each group one gallery, the groups one grid for the arrow keys),
 * the search its `TextInput`, the fold button its `IconButton`. The Gallery's pointer drag starts
 * the drag out of the library, draws the copy under the pointer, reports each move on the way (`onMove`,
 * the canvas's preview) and says where it was let go or that it was cancelled (`onEnd`); the board
 * takes the drop.
 */
import { useLayoutEffect, useMemo, useRef, useState } from 'react'
import { IconButton, PanelSection, TextInput, useKitEditor } from '@kition/sdk/editor'
import { Gallery, type GalleryItem, type GalleryPointerDragOptions } from '@kition/tessera/ui'
import { ChevronDownIcon, ChevronUpIcon, SearchIcon } from '@kition/tessera/icons/react'

/** `shape.previews`'s answer. */
export type Previews = { groups: { id: string; shapes: { shape: string; svg: string }[] }[] }

/** A library cell dragged over the page: where the pointer is (client coordinates), or its end. */
export type ShapeDrag = { shape: string; clientX: number; clientY: number; phase: 'move' | 'drop' | 'cancel' }

export function isPreviews(value: unknown): value is Previews {
  const groups = (value as { groups?: unknown } | null)?.groups
  return Array.isArray(groups) && groups.every((group) => typeof group?.id === 'string' && Array.isArray(group.shapes))
}

/**
 * A shape's picture: the engine's SVG, put into the page as the canvas puts the engine's fragments
 * (`board/layer.ts`). The string comes only from the engine's answer.
 */
function Picture({ svg }: { svg: string }) {
  const node = useRef<HTMLSpanElement>(null)
  useLayoutEffect(() => {
    if (node.current) node.current.innerHTML = svg
  }, [svg])
  return <span ref={node} className="board-library-picture" aria-hidden="true" />
}

export function ShapeLibrary({ previews, active, folded, onPick, onDrag }: { previews: Previews | null; active: string | null; folded: boolean; onPick: (shape: string) => void; onDrag: (drag: ShapeDrag) => void }) {
  const { t } = useKitEditor()
  const [search, setSearch] = useState('')
  // Opened whole from the folded row; folded again when the reason to fold changes.
  const [opened, setOpened] = useState(false)
  const [foldedBefore, setFoldedBefore] = useState(folded)
  if (foldedBefore !== folded) {
    setFoldedBefore(folded)
    setOpened(false)
  }
  const row = folded && !opened
  const rowRef = useRef<HTMLDivElement>(null)
  const root = useRef<HTMLDivElement>(null)

  // The groups with the shapes whose name holds the search, in the person's language.
  const shown = useMemo(() => {
    const wanted = row ? '' : search.trim().toLocaleLowerCase()
    return (previews?.groups ?? [])
      .map((group) => ({ id: group.id, shapes: group.shapes.filter(({ shape }) => !wanted || t(`shape.${shape}`).toLocaleLowerCase().includes(wanted)) }))
      .filter((group) => group.shapes.length > 0)
  }, [previews, row, search, t])

  // The folded row shows the active shape.
  useLayoutEffect(() => {
    const strip = rowRef.current
    const cell = strip?.querySelector<HTMLElement>('[aria-pressed="true"]')
    if (!strip || !cell) return
    const box = strip.getBoundingClientRect()
    const at = cell.getBoundingClientRect()
    if (at.left < box.left || at.right > box.right) strip.scrollLeft += at.left - box.left - box.width / 2 + at.width / 2
  }, [active, row])

  /**
   * A cell dragged out of the library: each of the Gallery's moves goes to the canvas for its preview,
   * until the Gallery's `onEnd`: let go (a drop where it is; the canvas takes it only over itself) or
   * cancelled by Escape, a lost window focus or a cancelled pointer. The pressed cell takes the
   * pointer as the drag starts, so the canvas under it sees no hover or press of its own meanwhile.
   */
  const startDrag: NonNullable<GalleryPointerDragOptions['onStart']> = (drag) => {
    const cell = root.current?.querySelector<HTMLElement>(`[data-gallery-key="${CSS.escape(drag.from)}"].kui-gallery-item`)
    try {
      cell?.setPointerCapture(drag.event.pointerId)
    } catch {
      // The pointer is already gone: the Gallery's onEnd ends the drag.
    }
  }
  const moveDrag: NonNullable<GalleryPointerDragOptions['onMove']> = (move) => {
    onDrag({ shape: move.from, clientX: move.x, clientY: move.y, phase: 'move' })
  }
  const endDrag: NonNullable<GalleryPointerDragOptions['onEnd']> = (_, end) => {
    onDrag({ shape: end.from, clientX: end.x, clientY: end.y, phase: end.cancelled ? 'cancel' : 'drop' })
  }
  const pictures = useMemo(() => new Map((previews?.groups ?? []).flatMap((group) => group.shapes.map(({ shape, svg }) => [shape, svg] as const))), [previews])
  const pointerDrag: GalleryPointerDragOptions = {
    keys: (key) => [key],
    // Nothing lands inside the library: the board takes the drop.
    canDrop: () => false,
    onDrop: () => undefined,
    onStart: startDrag,
    onMove: moveDrag,
    onEnd: endDrag,
    autoScroll: false,
    preview: (drag) => (
      <span className="board-library-ghost">
        <Picture svg={pictures.get(drag.from) ?? ''} />
      </span>
    ),
  }
  const items = (shapes: readonly { shape: string; svg: string }[]): GalleryItem[] =>
    shapes.map(({ shape, svg }) => ({ key: shape, label: t(`shape.${shape}`), preview: <Picture svg={svg} />, testId: `board-library-${shape}` }))
  const gallery = (label: string, shapes: readonly { shape: string; svg: string }[], folded: boolean) => (
    <Gallery
      label={label}
      group="board-shapes"
      cellRole="button"
      items={items(shapes)}
      selected={active}
      onPick={(shape) => onPick(shape)}
      columns={folded ? shapes.length : 5}
      fill={!folded}
      cellSize={32}
      gap={4}
      pointerDrag={pointerDrag}
    />
  )

  const body = row ? (
    <div ref={rowRef} className="board-library-row" data-testid="board-shape-library-row">
      {gallery(t('shapeLibrary'), shown.flatMap((group) => group.shapes), true)}
    </div>
  ) : (
    <div className="board-library" data-testid="board-shape-library-body">
      <TextInput
        type="search"
        size="xs"
        prefix={<SearchIcon size={12} aria-hidden="true" />}
        value={search}
        placeholder={t('shapeSearch')}
        aria-label={t('shapeSearch')}
        onChange={(event) => setSearch(event.target.value)}
        data-testid="board-shape-search"
      />
      {previews && !shown.length ? <div className="board-library-none kui-muted">{t('shapeNone')}</div> : null}
      {shown.map((group) => (
        <div key={group.id} className="board-library-group" data-testid={`board-shape-group-${group.id}`}>
          <div className="board-library-heading kui-muted">{t(`shapeGroup.${group.id}`)}</div>
          {gallery(t(`shapeGroup.${group.id}`), group.shapes, false)}
        </div>
      ))}
    </div>
  )

  const toggle = folded ? (
    <IconButton icon={opened ? ChevronUpIcon : ChevronDownIcon} label={opened ? t('shapeLibraryFold') : t('shapeLibraryOpen')} size="2xs" aria-expanded={opened} onClick={() => setOpened((now) => !now)} data-testid="board-shapes-toggle" />
  ) : null

  return (
    <PanelSection id="panel:shapes" title={t('shapeLibrary')} testId="board-shape-library" actions={toggle}>
      <div ref={root} className="board-library-frame" data-folded={row ? 'true' : 'false'} data-testid="board-shape-library-state">
        {body}
      </div>
    </PanelSection>
  )
}

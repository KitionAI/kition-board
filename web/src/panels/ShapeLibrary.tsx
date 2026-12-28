/**
 * The shape picker: every shape of `shapeKind` in the library's four groups (basic, flowchart,
 * arrows, marks), with a search by name, in a popover beside the tool rail. The rail's Shape button
 * (and Insert › Shape) opens it; it closes on a pick, Escape or a press outside it. The groups and
 * each shape's picture are the engine's (`shape.previews`: the renderer's own outline of each shape,
 * asked for once when the board opens, `board/sync.ts`), so the picker has no shape table or drawing
 * of its own and cannot disagree with the canvas. A click makes the shape the shape tool's (the
 * current one is marked); a cell dragged out of the picker and let go over the canvas makes that
 * shape where it was let go: the canvas previews the box while the pointer is over it (`onDrag`).
 *
 * The popover is Tessera's `AnchoredPanel`, the cells its `Gallery` (each group one gallery, the
 * groups one grid for the arrow keys), the search its `TextInput`. The Gallery's pointer drag starts
 * the drag out of the picker, draws the copy under the pointer, reports each move on the way
 * (`onMove`, the canvas's preview) and says where it was let go or that it was cancelled (`onEnd`);
 * the board takes the drop.
 */
import { useLayoutEffect, useMemo, useRef, useState } from 'react'
import { TextInput, useKitEditor } from '@kition/base/editor'
import { AnchoredPanel, Gallery, type GalleryItem, type GalleryPointerDragOptions, type LayerAnchor } from '@kition/tessera/ui'
import { SearchIcon } from '@kition/tessera/icons/react'

/** Cells a row, their size and gap (px), and the popover's padding: its width follows. */
const COLUMNS = 6
const CELL = 32
const GAP = 4
const PADDING = 12
export const PICKER_WIDTH = COLUMNS * CELL + (COLUMNS - 1) * GAP + 2 * PADDING + 2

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

export function ShapeLibrary({ previews, active, anchor, offset, open, onClose, onPick, onDrag }: { previews: Previews | null; active: string | null; anchor: LayerAnchor; offset: number; open: boolean; onClose: () => void; onPick: (shape: string) => void; onDrag: (drag: ShapeDrag) => void }) {
  const { t } = useKitEditor()
  const [search, setSearch] = useState('')
  const root = useRef<HTMLDivElement>(null)

  // The groups with the shapes whose name holds the search, in the person's language.
  const shown = useMemo(() => {
    const wanted = search.trim().toLocaleLowerCase()
    return (previews?.groups ?? [])
      .map((group) => ({ id: group.id, shapes: group.shapes.filter(({ shape }) => !wanted || t(`shape.${shape}`).toLocaleLowerCase().includes(wanted)) }))
      .filter((group) => group.shapes.length > 0)
  }, [previews, search, t])

  /**
   * A cell dragged out of the picker: each of the Gallery's moves goes to the canvas for its preview,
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
    // Nothing lands inside the picker: the board takes the drop.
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

  return (
    <AnchoredPanel
      open={open}
      anchor={anchor}
      onClose={onClose}
      side="end"
      align="start"
      offset={offset}
      width={PICKER_WIDTH}
      role="dialog"
      label={t('shapeLibrary')}
      className="board-shape-picker"
      testId="board-shape-picker"
      panelRef={root}
    >
      <div className="board-library" data-testid="board-shape-library">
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
            <div className="board-library-heading">{t(`shapeGroup.${group.id}`)}</div>
            <Gallery
              label={t(`shapeGroup.${group.id}`)}
              group="board-shapes"
              cellRole="button"
              items={items(group.shapes)}
              selected={active}
              onPick={(shape) => onPick(shape)}
              columns={COLUMNS}
              cellSize={CELL}
              gap={GAP}
              pointerDrag={pointerDrag}
            />
          </div>
        ))}
      </div>
    </AnchoredPanel>
  )
}

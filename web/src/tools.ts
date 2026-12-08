/**
 * The editor's tools (the tool rail and their letters): select, hand, shape, sticky note, text,
 * connector, pen, highlighter and eraser in one slot, frame, and picture. The shape tool is one rail
 * button: a click on it opens the shape picker beside the rail (`panels/ShapeLibrary.tsx`, all 44
 * shapes in the engine's groups), and the button shows the shape it draws next.
 *
 * Ported from Kition's `packages/board-editor/src/components/WhiteboardToolbar.tsx` (`TOOLS`, the
 * shape button and its palette, the picture button) and `WhiteboardShapePalette.tsx`
 * (`WHITEBOARD_PALETTE_SHAPE_TYPES`), on kit-editor's `ToolRail` instead of a floating bar.
 */
import { ArrowDownIcon as ArrowDown, ArrowLeftIcon as ArrowLeft, ArrowRightIcon as ArrowRight, ArrowUpIcon as ArrowUp, CheckIcon as Check, CircleIcon as Circle, CloudIcon as Cloud, DiamondIcon as Diamond, EraserIcon as Eraser, FileSymlinkIcon as FileSymlink, FrameIcon as Frame, HandIcon as Hand, HeartIcon as Heart, HexagonIcon as Hexagon, HighlighterIcon as Highlighter, ImageIcon, Link2Icon as Link2, MinusIcon as Minus, MousePointer2Icon as MousePointer2, MoveUpRightIcon as MoveUpRight, NetworkIcon as Network, ParallelogramIcon as Parallelogram, PencilIcon as Pencil, PillIcon as Pill, SquareIcon as Square, SquareCheckIcon as SquareCheck, SquareXIcon as SquareX, StarIcon as Star, StickyNoteIcon as StickyNote, TriangleIcon as Triangle, TypeIcon as Type, type IconComponent } from '@kition/tessera/icons/react'

/** What a pointer gesture on the canvas does. */
export type Tool = 'select' | 'hand' | 'shape' | 'note' | 'mindmap' | 'text' | 'connector' | 'pen' | 'highlight' | 'eraser' | 'frame'

/** The rail button's icon for 18 shapes of `shapeKind` (the engine's `SHAPE_KINDS`); any other shows the rectangle's. */
export const SHAPES: ReadonlyArray<{ shape: string; icon: IconComponent }> = [
  { shape: 'rectangle', icon: Square },
  { shape: 'ellipse', icon: Circle },
  { shape: 'triangle', icon: Triangle },
  { shape: 'diamond', icon: Diamond },
  { shape: 'hexagon', icon: Hexagon },
  { shape: 'pill', icon: Pill },
  { shape: 'parallelogram', icon: Parallelogram },
  { shape: 'star', icon: Star },
  { shape: 'cloud', icon: Cloud },
  { shape: 'heart', icon: Heart },
  { shape: 'xBox', icon: SquareX },
  { shape: 'checkBox', icon: SquareCheck },
  { shape: 'check', icon: Check },
  { shape: 'arrowLeft', icon: ArrowLeft },
  { shape: 'arrowRight', icon: ArrowRight },
  { shape: 'arrowUp', icon: ArrowUp },
  { shape: 'arrowDown', icon: ArrowDown },
  { shape: 'line', icon: Minus },
]

/** A rail entry: `id` is the rail's (`shape:<type>` for a shape), `tool` what the canvas does. */
export type BoardTool = { id: string; label: string; icon: IconComponent; shortcut: string | null; group?: number; tool: Tool | 'image' | 'card' | 'link' }

/** The rail, top to bottom; `label` is a key of the editor's strings. */
export const TOOLS: readonly BoardTool[] = [
  { id: 'select', label: 'toolSelect', icon: MousePointer2, shortcut: 'V', tool: 'select' },
  { id: 'hand', label: 'toolHand', icon: Hand, shortcut: 'H', tool: 'hand' },
  { id: 'shape', label: 'toolShape', icon: Square, shortcut: 'R', tool: 'shape' },
  { id: 'note', label: 'toolNote', icon: StickyNote, shortcut: 'N', tool: 'note' },
  { id: 'mindmap', label: 'toolMindMap', icon: Network, shortcut: 'M', tool: 'mindmap' },
  { id: 'text', label: 'toolText', icon: Type, shortcut: 'T', tool: 'text' },
  { id: 'connector', label: 'toolConnector', icon: MoveUpRight, shortcut: 'A', tool: 'connector' },
  { id: 'pen', label: 'toolPen', icon: Pencil, shortcut: 'P', group: 2, tool: 'pen' },
  { id: 'highlight', label: 'toolHighlight', icon: Highlighter, shortcut: 'L', group: 2, tool: 'highlight' },
  { id: 'eraser', label: 'toolEraser', icon: Eraser, shortcut: 'E', group: 2, tool: 'eraser' },
  { id: 'frame', label: 'toolFrame', icon: Frame, shortcut: 'F', tool: 'frame' },
  { id: 'image', label: 'toolImage', icon: ImageIcon, shortcut: null, tool: 'image' },
  { id: 'card', label: 'toolCard', icon: FileSymlink, shortcut: null, group: 3, tool: 'card' },
  { id: 'link', label: 'toolLink', icon: Link2, shortcut: null, group: 3, tool: 'link' },
]

/** The tool a letter picks (the shape letter picks the last shape used). */
export const TOOL_KEYS: Readonly<Record<string, Tool>> = { v: 'select', h: 'hand', r: 'shape', n: 'note', m: 'mindmap', t: 'text', a: 'connector', p: 'pen', l: 'highlight', e: 'eraser', f: 'frame' }

/** The rail button's icon while the shape tool draws `shapeKind`. */
export function shapeIcon(shapeKind: string): IconComponent {
  return SHAPES.find(({ shape }) => shape === shapeKind)?.icon ?? Square
}

/** A highlighter stroke's look (v1 `DEFAULT_WHITEBOARD_HIGHLIGHT_STYLE`). */
export const HIGHLIGHT_STYLE = { strokeColor: 'yellow', strokeSize: 'extraLarge', opacity: 0.45 } as const

/** The pictures the picture tool takes. */
export const PICTURE_EXTENSIONS = ['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg']

/**
 * The board's menus: one catalog of rows (`catalogTabs`), drawn by kit-editor's `EditorFrame` as
 * drop-down menus in Menus and as the generated ribbon in Classic. The File menu is kit-editor's
 * (`fileMenu`). Engine rows run the engine's commands (on the selection, through `App`'s
 * `onCommand`); `kit:` rows are the editor's own and run what its keys, rail and canvas menu run:
 * the clipboard and Select all (the canvas), the Insert rows (the rail's tools, the From text and
 * preset dialogs), the stacking order (`element.reorder` with its `placement`), the frame's zoom
 * commands, the view's toggles and the document's theme.
 */
import type { MenuRow } from '@kition/base/editor'
import type { DocumentTheme } from './documentTheme'
import { TOOLS } from './tools'

const row = (path: readonly string[], label: string, command: string, shortcut: string | null = null): MenuRow => ({ path, label, command, shortcut })
const kit = (path: readonly string[], label: string, name: string, shortcut: string | null = null) => row(path, label, `kit:${name}`, shortcut)
const SEPARATOR = (path: readonly string[]): MenuRow => ({ path, label: '---', command: '---' })

const EDIT = ['Edit']
const INSERT = ['Insert']
const ARRANGE = ['Arrange']
const ORDER = ['Arrange', 'Order']
const ALIGN = ['Arrange', 'Align']
const PAGE = ['Page']
const VIEW = ['View']
const DOCUMENT_THEME = ['View', 'Document theme']

/** The menus in the menu bar's order (after File). */
export const MENU_ORDER = ['Edit', 'Insert', 'Arrange', 'Page', 'View'] as const

/** Menus kept in a read-only board (File keeps its exports, Print… and Properties…). */
export const VIEW_MENUS = ['View']

/**
 * The Insert menu's tool rows, in the rail's order: each picks the rail's tool (`rail`, a rail id),
 * as a click on the rail does; Shape picks the shape tool with the shape used last and opens the
 * shape picker beside the rail. Picture and Card name the engine's commands (`image.insert`,
 * `card.add`) and run the rail's tools too (`INSERT_ENGINE_ROWS`): the editor's own rows, since the
 * commands' parameters (the page among them) are what the tools fill in, not a dialog.
 */
export const INSERT_TOOLS: ReadonlyArray<{ name: string; rail: string; label: string }> = [
  { name: 'tool.shape', rail: 'shape', label: 'toolShape' },
  ...(['note', 'mindmap', 'text', 'connector', 'pen', 'highlight', 'frame'] as const).map((rail) => ({ name: `tool.${rail}`, rail, label: TOOLS.find((tool) => tool.id === rail)?.label ?? rail })),
]

/** The Insert rows of engine commands, by the rail tool each runs instead of a parameters dialog. */
export const INSERT_ENGINE_ROWS: ReadonlyArray<{ command: string; rail: string; label: string }> = [
  { command: 'image.insert', rail: 'image', label: 'toolImage' },
  { command: 'card.add', rail: 'card', label: 'toolCard' },
]

/** The stacking order rows, by the `placement` of `element.reorder` each runs. */
export const ORDER_ROWS: ReadonlyArray<{ name: string; placement: 'front' | 'forward' | 'backward' | 'back'; label: string }> = [
  { name: 'arrange.bringToFront', placement: 'front', label: 'menuFront' },
  { name: 'arrange.bringForward', placement: 'forward', label: 'menuForward' },
  { name: 'arrange.sendBackward', placement: 'backward', label: 'menuBackward' },
  { name: 'arrange.sendToBack', placement: 'back', label: 'menuBack' },
]

/** The frame's zoom commands, run without parameters (the frame answers them). */
export const ZOOM_ROWS: ReadonlyArray<{ name: string; label: string; shortcut: string | null }> = [
  { name: 'view.zoomIn', label: 'zoomIn', shortcut: 'Cmd+=' },
  { name: 'view.zoomOut', label: 'zoomOut', shortcut: 'Cmd+-' },
  { name: 'view.zoomToFit', label: 'menuZoomToFit', shortcut: 'Cmd+0' },
  { name: 'view.zoomToActual', label: 'menuZoomToActual', shortcut: 'Shift+0' },
]

/** The Document theme rows, by the choice each is (`documentTheme.ts`). */
export const DOCUMENT_THEME_ROWS: ReadonlyArray<{ name: string; theme: DocumentTheme; label: string }> = [
  { name: 'document-theme-app', theme: 'app', label: 'menuThemeApp' },
  { name: 'document-theme-light', theme: 'light', label: 'menuThemeLight' },
  { name: 'document-theme-dark', theme: 'dark', label: 'menuThemeDark' },
]

/** The `kit:` rows that only look (kept in a read-only board). */
const LOOKING = new Set(['kit:edit.copy', 'kit:edit.selectAll', 'kit:view.minimap', ...[...ZOOM_ROWS, ...DOCUMENT_THEME_ROWS].map(({ name }) => `kit:${name}`)])

/** Whether a `kit:` row changes the board (or shows what only an editable board has): left out of a read-only board's menus. */
export function kitRowEdits(command: string) {
  return command.startsWith('kit:') && !LOOKING.has(command)
}

/**
 * Every menu row but File's, in menu order; `t` gives the editor's own rows their labels in the
 * host's locale (the engine's rows keep the engine's English titles, which `phrase` translates).
 * Declared in `defineKitUi` (in English), so each `kit:` row has its Kit UI id `control:<name>`.
 */
export function boardMenus(t: (key: string) => string): readonly MenuRow[] {
  return [
    row(EDIT, 'Undo', 'edit.undo'),
    row(EDIT, 'Redo', 'edit.redo'),
    SEPARATOR(EDIT),
    kit(EDIT, t('commonCut'), 'edit.cut', 'Cmd+X'),
    kit(EDIT, t('commonCopy'), 'edit.copy', 'Cmd+C'),
    kit(EDIT, t('commonPaste'), 'edit.paste', 'Cmd+V'),
    SEPARATOR(EDIT),
    row(EDIT, 'Duplicate', 'edit.duplicate'),
    row(EDIT, 'Delete', 'edit.delete'),
    SEPARATOR(EDIT),
    kit(EDIT, t('menuSelectAll'), 'edit.selectAll', 'Cmd+A'),

    ...INSERT_TOOLS.map(({ name, label }) => kit(INSERT, t(label), name, TOOLS.find((tool) => tool.id === name.slice('tool.'.length))?.shortcut ?? (name === 'tool.shape' ? 'R' : null))),
    ...INSERT_ENGINE_ROWS.map(({ command, label }) => kit(INSERT, t(label), command)),
    kit(INSERT, t('toolLink'), 'tool.link'),
    SEPARATOR(INSERT),
    kit(INSERT, t('fromTextMenu'), 'diagram.fromText'),
    kit(INSERT, t('fromPresetMenu'), 'preset.open'),

    row(ARRANGE, 'Rotate', 'element.rotate'),
    row(ARRANGE, 'Fit frame to content', 'frame.fit'),
    row(ARRANGE, 'Group', 'arrange.group'),
    row(ARRANGE, 'Ungroup', 'arrange.ungroup'),
    ...ORDER_ROWS.map(({ name, label }) => kit(ORDER, t(label), name)),
    row(ARRANGE, 'Lock', 'element.lock'),
    row(ARRANGE, 'Tidy up', 'layout.apply'),
    SEPARATOR(ARRANGE),
    row(ALIGN, 'Align', 'layout.align'),
    row(ALIGN, 'Distribute', 'layout.distribute'),
    row(ALIGN, 'Stack', 'layout.stack'),

    row(PAGE, 'Add page', 'page.add'),
    row(PAGE, 'Rename page', 'page.rename'),
    row(PAGE, 'Duplicate page', 'page.duplicate'),
    row(PAGE, 'Delete page', 'page.delete'),
    row(PAGE, 'Move page', 'page.move'),

    ...ZOOM_ROWS.map(({ name, label, shortcut }) => kit(VIEW, t(label), name, shortcut)),
    SEPARATOR(VIEW),
    kit(VIEW, t('menuMinimap'), 'view.minimap'),
    kit(VIEW, t('menuStylePanel'), 'view.stylePanel'),
    SEPARATOR(VIEW),
    // The document area alone, light or dark: the person's choice, never written into the board.
    ...DOCUMENT_THEME_ROWS.map(({ name, label }) => kit(DOCUMENT_THEME, t(label), name)),
  ]
}

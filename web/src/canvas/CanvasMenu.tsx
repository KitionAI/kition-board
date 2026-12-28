/**
 * The canvas's right-click menu (design note 4.3): on elements Cut, Copy, Paste, Delete (KitCommon
 * CM-S4: first, in this order, with the shared labels) | Duplicate | Bring to front, Bring forward,
 * Send backward, Send to back | Group, Ungroup | Lock or Unlock | New comment; on the empty canvas
 * Paste and Select all | New comment; in a read-only board Copy only, and for a person who may
 * comment New comment, on elements and on the empty canvas. New comment starts a thread on the
 * elements the menu opened on, or at the point of the board it opened at (comments-by-hand-1216,
 * H3; the empty canvas's row for the editor too, plan section 5.2 D1). Each other row is one engine command on the elements the
 * menu opened on (or a copy, which changes nothing), and a row that cannot apply is disabled.
 * kit-editor's `ContextMenu`, as the page tabs' menu. The clipboard rows are the board's own, not
 * `clipboardItems()`: a board copies through its canvas (the system clipboard and the board's
 * payload), cuts as a copy and `edit.delete`, and its engine has no `edit.cut`.
 */
import { ContextMenu, MenuItem, MenuSeparator, type ContextMenuPoint, type Strings } from '@kition/base/editor'

export type CanvasAction = 'copy' | 'cut' | 'paste' | 'duplicate' | 'front' | 'forward' | 'backward' | 'back' | 'group' | 'ungroup' | 'lock' | 'unlock' | 'delete' | 'select-all' | 'comment'

/** Where the menu is and what its rows can do. */
export type CanvasMenuState = {
  at: ContextMenuPoint
  /** On elements (the selection, which the right-click made when it was on another element), or on the empty canvas. */
  on: 'elements' | 'canvas'
  readOnly: boolean
  /** The person may comment: the menu has New comment. */
  canComment: boolean
  /** A copy here, or a system clipboard the editor may read. */
  canPaste: boolean
  /** Some element, or something inside one, is locked: Cut, Delete and Group cannot apply. */
  locked: boolean
  /** Every element is locked: the row unlocks them. */
  allLocked: boolean
  /** Two or more elements. */
  several: boolean
  /** A group among them. */
  groups: boolean
}

export function CanvasMenu({ menu, t, onAction, onClose }: { menu: CanvasMenuState | null; t: Strings; onAction: (action: CanvasAction) => void; onClose: () => void }) {
  const row = (action: CanvasAction, label: string, disabled = false) => (
    <MenuItem key={action} label={t(label)} disabled={disabled} onSelect={() => onAction(action)} testId={`board-canvas-menu-${action}`} />
  )
  const rows = () => {
    if (!menu) return null
    const comment = menu.canComment ? [row('comment', 'commentNew')] : []
    if (menu.readOnly) return menu.on === 'elements' ? [row('copy', 'commonCopy'), ...comment] : comment
    if (menu.on === 'canvas') return [row('paste', 'commonPaste', !menu.canPaste), row('select-all', 'menuSelectAll'), ...(comment.length ? [<MenuSeparator key="before-comment" />, ...comment] : [])]
    return [
      row('cut', 'commonCut', menu.locked),
      row('copy', 'commonCopy'),
      row('paste', 'commonPaste', !menu.canPaste),
      row('delete', 'commonDelete', menu.locked),
      <MenuSeparator key="before-duplicate" />,
      row('duplicate', 'menuDuplicate'),
      <MenuSeparator key="before-order" />,
      row('front', 'menuFront'),
      row('forward', 'menuForward'),
      row('backward', 'menuBackward'),
      row('back', 'menuBack'),
      <MenuSeparator key="before-group" />,
      row('group', 'menuGroup', !menu.several || menu.locked),
      row('ungroup', 'menuUngroup', !menu.groups || menu.locked),
      <MenuSeparator key="before-lock" />,
      menu.allLocked ? row('unlock', 'menuUnlock') : row('lock', 'menuLock'),
      ...(comment.length ? [<MenuSeparator key="before-comment" />, ...comment] : []),
    ]
  }
  return (
    <ContextMenu at={menu?.at ?? null} onClose={onClose} label={t('canvasMenu')} testId="board-canvas-menu">
      {rows()}
    </ContextMenu>
  )
}

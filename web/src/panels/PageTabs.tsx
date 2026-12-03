/**
 * The board's pages under the canvas: Add page, then one tab per page in
 * the board's order, the shown page marked. The design notes name no whiteboard the pages follow, so
 * the bar is the kit family's own part tabs (kition-sheet's sheet tabs).
 *
 * A click or Enter shows a page (`page.activate`: editor state, not an edit). The arrows, Home and
 * End move between the tabs; F2 or a double-click renames; the context menu (right-click, the shown
 * tab's arrow, Shift+F10 or the menu key) renames, duplicates (and shows the copy), moves left or
 * right, and deletes (not the board's last page, the engine's rule). Escape gives the keys back to
 * the canvas. Every change is one engine command and one undo step; the engine decides which page
 * is shown after an undo or when the shown page goes. A viewer only switches pages: it has no Add
 * page, no tab menu and no rename.
 *
 * The strip is Tessera's `Tabs` with `activation="manual"`: the arrows move the focus only and Enter
 * or Space shows the focused page (web/tests/pages.mjs, "the focus alone does not switch"); its
 * `onEscape` gives the keys to the canvas. A click on another tab shows it and gives the keys to the
 * canvas as well (`onChange`'s `how` is `pointer`; after Enter or Space the keys stay on the tab).
 * Other keys on a tab stay in the strip, so a tool letter or Delete does not act on the canvas from
 * here; Cmd/Ctrl shortcuts (Cmd/Ctrl+arrow, Home, End too: `passModifiedKeys`) go on to the editor.
 */
import { useRef, useState } from 'react'
import { PlusIcon as Plus } from '@kition/tessera/icons/react'
import { ContextMenu, IconButton, MenuItem, MenuSeparator, useKitEditor, useReadOnly, type ContextMenuPoint } from '@kition/sdk/editor'
import { RibbonSplitArrow, Tabs, type TabChangeHow } from '@kition/tessera/ui'

export type PageTab = { id: string; name: string }

/** The most characters of a page name (the engine's rule, `crates/engine/model/src/pages.rs`). */
const MAX_NAME = 200

export function PageTabs({ pages, shown, onDone }: { pages: readonly PageTab[]; shown: string | null; onDone: () => void }) {
  const { run, t } = useKitEditor()
  const readOnly = useReadOnly()
  const current = shown ?? pages[0]?.id ?? null
  const [renaming, setRenaming] = useState<string | null>(null)
  const [menu, setMenu] = useState<{ page: string; at: ContextMenuPoint } | null>(null)
  const strip = useRef<HTMLDivElement>(null)

  const show = (page: string, how: TabChangeHow) => {
    if (page === current) return
    void run('page.activate', { page })
    if (how === 'pointer') onDone()
  }
  const startRename = (page: string) => {
    if (readOnly) return
    setMenu(null)
    setRenaming(page)
  }
  /** Ends a rename: a changed, non-blank name is sent; Tessera gives the keys back to the tab. */
  const endRename = (page: string, text: string | null) => {
    setRenaming(null)
    const to = text?.trim()
    const from = pages.find((listed) => listed.id === page)?.name
    if (to && to !== from) void run('page.rename', { page, name: to.slice(0, MAX_NAME) })
  }
  const duplicate = async (page: string) => {
    const answer = await run('page.duplicate', { page })
    const copy = answer ? (JSON.parse(answer) as { page?: unknown }).page : null
    if (typeof copy === 'string') await run('page.activate', { page: copy })
  }
  const menuAt = (page: string): ContextMenuPoint => {
    const box = strip.current?.querySelector(`[role=tab][data-page="${CSS.escape(page)}"]`)?.getBoundingClientRect()
    return box ? { x: box.left, y: box.top } : { x: 0, y: 0 }
  }

  const menuPage = menu ? pages.find((page) => page.id === menu.page) ?? null : null
  const menuIndex = menuPage ? pages.indexOf(menuPage) : -1
  const close = () => setMenu(null)

  return (
    <div className="board-pages" data-testid="board-pages">
      {/* A viewer has no Add page (absent, not disabled). */}
      {readOnly ? null : <IconButton icon={Plus} label={t('addPage')} onClick={() => void run('page.add', { activate: true })} data-testid="board-page-add" />}
      <div
        ref={strip}
        className="board-page-strip"
        onKeyDown={(event) => {
          // Undo, Redo, Save and the other shortcuts go on to the editor; the canvas's own keys (tool
          // letters, Delete) do not act on a page from here.
          if (!event.metaKey && !event.ctrlKey) event.stopPropagation()
        }}
        // A viewer's right-click opens nothing, not the browser's menu either.
        onContextMenu={(event) => event.preventDefault()}
      >
        <Tabs
          size="2xs"
          label={t('pages')}
          testId="board-page-tabs"
          activation="manual"
          keepActiveInView
          wheelScroll
          passModifiedKeys
          items={pages.map((page) => ({
            key: page.id,
            label: page.name,
            text: page.name,
            title: page.name,
            testId: `board-page-tab-${page.id}`,
            data: { page: page.id },
            action:
              page.id === current && !readOnly ? (
                <RibbonSplitArrow
                  label={t('pageMenu')}
                  open={menu?.page === page.id}
                  tabIndex={-1}
                  onClick={(event) => {
                    const box = event.currentTarget.getBoundingClientRect()
                    setMenu({ page: page.id, at: { x: box.left, y: box.top } })
                  }}
                  data-testid="board-page-menu-arrow"
                />
              ) : undefined,
          }))}
          activeKey={current}
          onChange={show}
          onEscape={() => onDone()}
          onRenameRequest={readOnly ? undefined : startRename}
          renaming={renaming}
          onRename={endRename}
          renameLabel={t('pageName')}
          renameTestId="board-page-rename"
          renameMaxLength={MAX_NAME}
          renameGrow
          onContextMenu={
            readOnly
              ? undefined
              : (page, event) => {
                  setMenu({ page, at: 'clientX' in event ? { x: event.clientX, y: event.clientY } : menuAt(page) })
                }
          }
        />
      </div>
      <ContextMenu at={menu?.at ?? null} onClose={close} label={t('pageMenu')} testId="board-page-menu">
        {menuPage ? (
          <>
            <MenuItem label={t('renamePage')} shortcut="F2" onSelect={() => startRename(menuPage.id)} testId="board-page-menu-rename" />
            <MenuItem label={t('duplicatePage')} onSelect={() => void duplicate(menuPage.id)} testId="board-page-menu-duplicate" />
            <MenuItem label={t('movePageLeft')} disabled={menuIndex <= 0} onSelect={() => void run('page.move', { page: menuPage.id, placement: 'previous' })} testId="board-page-menu-left" />
            <MenuItem
              label={t('movePageRight')}
              disabled={menuIndex >= pages.length - 1}
              onSelect={() => void run('page.move', { page: menuPage.id, placement: 'next' })}
              testId="board-page-menu-right"
            />
            <MenuSeparator />
            {/* A board keeps at least one page (the engine's rule): the last page's Delete is off. */}
            <MenuItem label={pages.length > 1 ? t('deletePage') : t('deleteLastPage')} disabled={pages.length <= 1} onSelect={() => void run('page.delete', { page: menuPage.id })} testId="board-page-menu-delete" />
          </>
        ) : null}
      </ContextMenu>
    </div>
  )
}

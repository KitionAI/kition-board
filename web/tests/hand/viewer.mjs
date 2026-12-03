// A viewer's board by hand: node tests/hand/viewer.mjs [chromium|webkit] [scenario ...]
// The sample board opened read-only (`?role=viewer`, the host's mode `view`) invites no editing.
// The page bar has its tabs and no Add page, tab menu or rename; there is no side panel (no style
// sections, no "Select something…" prompt, no shape library); the menus hold no row that edits a
// page; and a selected sticky note shows its outline only (no resize, rotate or connect handles, no
// selection bar), does not move when dragged, opens no text box on a double-click and stays through
// Delete, Backspace, Cmd/Ctrl+X and Cmd/Ctrl+D. Nothing marks the board changed.
// A person's mouse and keys only. The cases under cases/board.editor.viewer name these scenarios.
import { open } from './harness.mjs'

const which = process.argv[2] ?? 'chromium'
const h = await open(which, 'modes=classic&role=viewer')
const { page, kit, mod, step, until, board, centre, selection, shown, editorOpen, sameBox, fmt, drag, run } = h

// The elements of web/public/sample/Sample.kboard: a frame holding a sticky note and a pill, and a connector between them.
const STICKY = '01a167b8-27b0-713c-90df-3fad3fdad2e8'
const PILL = '01a167b8-27b0-713c-90df-3fae464b2f91'
const CONNECTOR = '01a167b8-27b1-73ba-ab85-02a9a32f5880'
const FRAME = '01a167b8-27b1-73ba-ab85-02a842abfabe'
const ALL = [FRAME, STICKY, PILL, CONNECTOR]

const count = (testId) => kit.getByTestId(testId).count()
const countOf = (selector) => kit.locator(selector).count()
const worldBox = (id) => board((id) => window.kitBoard.worldBox(id), id)
/** Whether every element of the sample is drawn on the canvas. */
const allDrawn = () => board((ids) => ids.every((id) => document.querySelector(`[data-testid="board-elements"] [data-id="${id}"]`) != null), ALL)
/** Every `document/changed` the editor sent says the board is unchanged (not dirty, revision 0). */
const unchanged = () => page.evaluate(() => (window.devHost.changes ?? []).every((change) => !change?.dirty && (change?.revision ?? 0) === 0))
/** Selects the sticky note with a click and waits for the selection. */
const pickSticky = async () => {
  const at = await centre(STICKY)
  await page.mouse.click(at.x, at.y)
  return until(async () => JSON.stringify(await selection()) === JSON.stringify([STICKY]))
}

step('the viewer shows the sample board', await until(allDrawn, 200), JSON.stringify(await shown()))
// A known view (a view setting, not an edit): 100%, the board's origin at the canvas corner.
await board(() => window.kitBoard.setViewport({ x: 0, y: 0, zoom: 1 }))
const initial = await shown()
/** Whether the board shows what it showed when it opened. */
const asOpened = async () => (await allDrawn()) && JSON.stringify(await shown()) === JSON.stringify(initial)

await run([
  ['viewer-page-bar', async () => {
    const tab = kit.locator('[data-testid^="board-page-tab-"]').first()
    step('the page bar shows the page tabs', (await count('board-pages')) === 1 && (await tab.count()) === 1)
    step('no Add page button (absent, not disabled)', (await count('board-page-add')) === 0)
    step('no page menu arrow on the shown tab', (await count('board-page-menu-arrow')) === 0)
    await tab.click({ button: 'right' })
    await page.waitForTimeout(300)
    step('a right-click on a tab opens no page menu', (await count('board-page-menu')) === 0)
    await tab.dblclick()
    await page.waitForTimeout(300)
    step('a double-click on a tab opens no rename field', (await count('board-page-rename')) === 0)
    await tab.focus()
    await page.keyboard.press('F2')
    await page.waitForTimeout(300)
    step('F2 on a tab opens no rename field', (await count('board-page-rename')) === 0)
    await page.keyboard.press('Escape')
    step('the board is unchanged', await unchanged())
  }],

  ['viewer-panel', async () => {
    const empty = async () =>
      (await count('board-style')) === 0 &&
      (await count('board-style-empty')) === 0 &&
      (await count('board-style-panel')) === 0 &&
      (await count('board-shape-picker')) === 0 &&
      (await count('board-shape-library')) === 0
    step('no side panel: no style sections and no shape library', await empty())
    step('no prompt to style or draw', (await kit.getByText('pick a drawing tool').count()) === 0 && (await kit.getByText('to change its style').count()) === 0)
    step('a click selects the sticky note', await pickSticky())
    await page.waitForTimeout(300)
    step('with a selection there is still no side panel', await empty())
    step('no resize or rotate handles', (await countOf('[data-testid^="board-handle-"]')) === 0)
    step('no connect handles', (await countOf('[data-testid^="board-connect-"]')) === 0)
    step('no selection bar', (await count('board-selection-bar')) === 0)
    await page.keyboard.press('Escape')
  }],

  ['viewer-menus', async () => {
    const viewTab = kit.getByTestId('ribbon-tab-View')
    if ((await viewTab.count()) > 0) await viewTab.click()
    await page.waitForTimeout(300)
    step('no menu row edits a page (New, Rename, Duplicate, Delete, Move page)', (await countOf('[data-testid*="-cmd-page."]')) === 0)
    for (const id of ['page.add', 'page.rename', 'page.duplicate', 'page.delete', 'page.move']) {
      step(`no ${id} row`, (await countOf(`[data-kit-ui-id="command:${id}"]`)) === 0)
    }
    step('no Page menu', (await count('ribbon-tab-Page')) === 0)
    step('no row that edits (Cut, Paste, the Insert tools, the stacking order)', (await countOf('[data-kit-ui-id="control:edit.cut"], [data-kit-ui-id="control:edit.paste"], [data-kit-ui-id^="control:tool."], [data-kit-ui-id^="control:arrange."], [data-kit-ui-id="control:view.stylePanel"]')) === 0)
    step('View keeps the zoom rows and the minimap', (await count('board-control-view.zoomIn')) === 1 && (await count('board-control-view.zoomToFit')) === 1 && (await count('board-control-view.minimap')) === 1)
  }],

  ['viewer-gestures', async () => {
    step('a click selects the sticky note', await pickSticky())
    const before = await worldBox(STICKY)
    const from = await centre(STICKY)
    await drag(from, { x: from.x + 120, y: from.y + 80 })
    await page.waitForTimeout(500)
    const after = await worldBox(STICKY)
    step('a drag does not move the sticky note', sameBox(before, after, 0.5), `${fmt(before)} -> ${fmt(after)}`)
    const at = await centre(STICKY)
    await page.mouse.dblclick(at.x, at.y)
    await page.waitForTimeout(400)
    step('a double-click opens no text box', !(await editorOpen()))
    await page.keyboard.press('Escape')
    // Right of the frame (which ends at x 840), clear of every element.
    const blank = await h.screen(1000, 200)
    await page.mouse.dblclick(blank.x, blank.y)
    await page.waitForTimeout(400)
    step('a double-click on the empty canvas makes no text', !(await editorOpen()) && (await asOpened()))
    await page.keyboard.press('Escape')
    await pickSticky()
    for (const key of ['Delete', 'Backspace', `${mod}+x`, `${mod}+d`]) await page.keyboard.press(key)
    await page.waitForTimeout(800)
    step('Delete, Backspace, Cut and Duplicate leave the board as it was', await asOpened(), JSON.stringify(await shown()))
    step('the board is unchanged', await unchanged())
  }],
])

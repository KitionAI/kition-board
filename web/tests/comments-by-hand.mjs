// Comments by hand (comments-by-hand-1216, rules H1-H10): a person selects something on a board
// and comments on exactly that, with the real mouse and keyboard, through the development host.
// The board is prepared through the host's connection (a sticky note with a sentence, a second
// page); commands otherwise only read the state back for a check (`comment.list`, inspect,
// `window.kitBoard`), except where a person has no way to do a thing (an element moved to another
// page), which the step says.
//
//   node tests/comments-by-hand.mjs <chromium|webkit> [--record <dir>]
//
// Without --record it is a test: every check must pass (exit status 1 otherwise). With --record it
// goes on after a failed check, takes a PNG of the 1440x900 page after each step into <dir> and
// writes <dir>/result.json. A check that needs what the installed @kition/base lacks is skipped and
// says so (found from the installed package, not from its version). Needs the engine and fonts
// built into public/ (pnpm run engine). Run it with no HTTP proxy set.
import { execFileSync } from 'node:child_process'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { agentInspect, agentRun, hostRun } from './agent-ids.mjs'

const which = process.argv[2] ?? 'chromium'
const at = process.argv.indexOf('--record')
const record = at > 0 ? resolve(process.argv[at + 1] ?? 'test-results/comments-by-hand') : null
if (record) mkdirSync(record, { recursive: true })
const commit = (() => {
  if (process.env.KIT_COMMIT) return process.env.KIT_COMMIT
  try {
    return execFileSync('git', ['rev-parse', 'HEAD'], { cwd: fileURLToPath(new URL('..', import.meta.url)), encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim()
  } catch {
    return 'unknown'
  }
})()
/**
 * Whether the installed @kition/base has the shared comment additions of its next release (the
 * selection's button, and with it the keyboard given back to the document after a comment field
 * closes, H10).
 */
const sdkNext = (() => {
  try {
    const types = readFileSync(fileURLToPath(new URL('../node_modules/@kition/base/dist/types/kit-editor/src/index.d.ts', import.meta.url)), 'utf8')
    return /CommentSelectionButton/.test(types)
  } catch {
    return false
  }
})()

const server = await createServer({ configFile: fileURLToPath(new URL('../vite.config.ts', import.meta.url)), server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit.launch() : chromium.launch({ args: process.platform === 'linux' ? ['--font-render-hinting=none'] : [] }))
const context = await browser.newContext({ viewport: { width: 1440, height: 900 } })
context.setDefaultTimeout(15000)
const page = await context.newPage()
const errors = []
page.on('pageerror', (error) => errors.push(error.message))
const kit = page.frameLocator('#kit')
const mod = (await page.evaluate(() => /Mac|iPhone|iPad/i.test(navigator.platform))) ? 'Meta' : 'Control'
const NEW_COMMENT_KEY = `${mod}+Alt+KeyM`

/** A failed check: the step ends with this note (in a test, the run fails). */
class Check extends Error {
  constructor(note, status = 'fail') {
    super(note)
    this.status = status
  }
}
const check = (ok, note, status = 'fail') => {
  if (!ok) throw new Check(note, status)
}
const steps = []
let current = null
/** A check the installed SDK cannot pass yet: said, and noted in the step, not failed. */
function skip(name, reason) {
  console.log(`  SKIP ${which} ${current?.id ?? '-'} ${name} - ${reason}`)
  current?.skipped.push(`${name}: ${reason}`)
}
/** A picture of this moment of the step, `<id>-<what>.png`; `main`: the step's picture (its `shot`). */
async function snap(what, main = false) {
  if (!record || !current) return
  // What the step opened has finished appearing (a popover fades in).
  await page.waitForTimeout(450)
  const name = `${current.id}-${what}.png`
  await page.screenshot({ path: join(record, name) }).catch(() => undefined)
  if (main) current.shot = name
}
async function step(id, rule, title, run) {
  let status = 'pass'
  let note
  current = { id, shot: null, skipped: [] }
  try {
    await run()
  } catch (error) {
    status = error instanceof Check ? error.status : 'fail'
    note = error instanceof Check ? error.message : `error: ${String(error?.message ?? error).split('\n')[0]}`
  }
  // No step ends with an error shown to the person ("The command failed").
  const failedToast = kit.locator('.kui-toast[data-level="error"]')
  if (status === 'pass' && (await visible(failedToast))) {
    status = 'fail'
    note = `an error shows: ${(await failedToast.first().textContent())?.trim()}`
  }
  if (status === 'pass' && current.skipped.length) note = `skipped: ${current.skipped.join('; ')}`
  let shot = current.shot
  if (record && !shot) {
    shot = `${id}.png`
    await page.waitForTimeout(450)
    await page.screenshot({ path: join(record, shot) }).catch(() => undefined)
  }
  current = null
  steps.push({ id, rule, title, status, ...(note ? { note } : {}), ...(record ? { shot } : {}) })
  console.log(`${status.toUpperCase()} ${which} ${id}${note ? ` - ${note}` : ''}`)
}

const until = async (test, tries = 60) => {
  for (let i = 0; i < tries; i += 1) {
    if (await test().catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}
const visible = async (locator) => (await locator.count()) > 0 && (await locator.first().isVisible())
const boxOf = async (locator) => ((await visible(locator)) ? locator.first().boundingBox() : null)
const frame = async () => (await page.$('#kit')).contentFrame()
const board = async (fn, arg) => (await frame()).evaluate(fn, arg)
const inspect = async () => {
  const answer = await agentInspect(page)
  return answer.details ?? answer
}
const threads = async () => (await agentRun(page, [{ command: 'comment.list', params: {} }], false)).completed[0]?.result?.threads ?? []
const threadOf = async (id) => (await threads()).find((t) => t.id === id) ?? null
const selection = () => board(() => window.kitBoard.selection())
/** The page point of board point (x, y). */
const screen = async (x, y) => {
  const box = await kit.getByTestId('board-svg').boundingBox()
  const v = await board(() => window.kitBoard.viewport())
  return { x: box.x + (x - v.x) * v.zoom, y: box.y + (y - v.y) * v.zoom }
}
/** The board point under page point (x, y). */
const world = async (x, y) => {
  const box = await kit.getByTestId('board-svg').boundingBox()
  const v = await board(() => window.kitBoard.viewport())
  return { x: v.x + (x - box.x) / v.zoom, y: v.y + (y - box.y) / v.zoom }
}
const worldBox = (id) => board((id) => window.kitBoard.worldBox(id), id)
/** An element's box on the page, in page pixels. */
const screenBox = async (id) => {
  const b = await worldBox(id)
  if (!b) return null
  const a = await screen(b.x0, b.y0)
  const c = await screen(b.x1, b.y1)
  return { x: a.x, y: a.y, width: c.x - a.x, height: c.y - a.y }
}
const centre = async (id) => {
  const b = await screenBox(id)
  return { x: b.x + b.width / 2, y: b.y + b.height / 2 }
}
const near = (a, b, by = 3) => Math.abs(a - b) <= by
const overlaps = (a, b) => a && b && a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
const panel = kit.getByTestId('board-comments-panel')
const composer = kit.getByTestId('board-comments-panel-composer-input')
const newThread = kit.getByTestId('board-comments-panel-new-thread')
const marker = (thread) => kit.getByTestId(`board-comment-marker-${thread}`)
/** Where an anchor's place starts (its elements, field, range start, point and page), as a key. */
const placeOf = (anchor) => JSON.stringify([anchor?.ids ?? [], anchor?.field ?? null, anchor?.range?.start ?? null, anchor?.point ?? null, anchor?.page ?? null])
const popover = (thread) => kit.getByTestId(`board-comment-marker-${thread}-popover`)
const panelRow = (thread) => kit.locator(`[data-testid="board-comments-panel-thread"][data-thread="${thread}"]`)
const pending = kit.getByTestId('board-comment-pending')
const placeMode = kit.getByTestId('board-comment-place')
const textBox = kit.getByTestId('board-text-editor')
/** Where a thread's pin points (its bottom-left corner), in page pixels; null without a pin. */
const pinAt = async (thread) => {
  const box = await boxOf(marker(thread))
  return box ? { x: box.x, y: box.y + box.height } : null
}
/** Whether the thread's pin is at the element's top-right corner. */
const pinOnCorner = async (thread, id) => {
  const pin = await pinAt(thread)
  const b = await worldBox(id)
  if (!pin || !b) return false
  const spot = await screen(b.x1, b.y0)
  return near(pin.x, spot.x) && near(pin.y, spot.y)
}
async function showPanel(shown) {
  if ((await visible(panel)) === shown) return
  const button = kit.getByTestId('board-comments')
  if (!(await visible(button))) return
  await button.click()
  await until(async () => (await visible(panel)) === shown, 30)
}
/** Starts a thread from the panel's New. */
async function panelNew() {
  await showPanel(true)
  const start = (await kit.getByTestId('board-comments-panel-new').count()) ? kit.getByTestId('board-comments-panel-new') : kit.getByTestId('board-comments-panel-empty-new')
  if (await visible(start)) await start.click()
}
/** Types a comment in the open field and sends it with Mod+Enter. */
async function send(text) {
  const focused = await composer.evaluate((node) => node === node.ownerDocument.activeElement).catch(() => false)
  if (!focused) await composer.click()
  await page.keyboard.type(text)
  await page.keyboard.press(`${mod}+Enter`)
}
/** Cancels an open comment field (Escape in it). */
async function cancelField() {
  if (await visible(composer)) {
    const focused = await composer.evaluate((node) => node === node.ownerDocument.activeElement).catch(() => false)
    if (!focused) await composer.click()
    await page.keyboard.press('Escape')
  }
  if (await visible(placeMode)) await page.keyboard.press('Escape')
  await until(async () => !(await visible(composer)) && !(await visible(placeMode)), 20)
}
/** Opens the canvas menu at a page point; answers its New Comment row, or null. */
async function contextRow(x, y) {
  await page.mouse.click(x, y, { button: 'right' })
  await kit.getByTestId('board-canvas-menu').first().waitFor({ timeout: 3000 }).catch(() => undefined)
  const row = kit.getByTestId('board-canvas-menu-comment')
  return (await visible(row)) ? row : null
}
async function closeMenu() {
  if (await visible(kit.locator('[role="menu"]'))) await page.keyboard.press('Escape')
  await until(async () => !(await visible(kit.locator('[role="menu"]'))), 10)
}
/** A press on the empty canvas, below the sample's frame: nothing selected. */
async function pressEmpty() {
  const spot = await screen(900, 700)
  await page.mouse.click(spot.x, spot.y)
  await until(async () => (await selection()).length === 0, 20)
}
/** Puts the board's camera where the steps expect it (zoom 1, the sample and the note in view). */
const home = () => board(() => window.kitBoard.setViewport({ x: 40, y: 40, zoom: 1 }))
async function openBoard(role) {
  // `kdm-state=1`: the development host keeps each document's KDM state, as a real host does; a
  // commenter's comments live there alone (a read-only document's file is never written).
  const query = new URLSearchParams({ locale: 'en-US', 'kdm-state': '1', ...(role ? { role } : {}) })
  if (page.url().startsWith(origin)) {
    await page.evaluate(async (search) => {
      history.replaceState(null, '', `${location.pathname}?${search}`)
      await window.devHost.reload()
    }, query.toString())
  } else {
    await page.goto(`${origin}/dev.html?${query}`)
  }
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
  await (await frame()).waitForFunction(() => window.kitBoard != null, null, { timeout: 60000 })
  await until(async () => (await board(() => window.kitBoard.shown())).length > 0, 200)
  await board(() => document.fonts.ready)
  await home()
  await page.waitForTimeout(300)
}
/**
 * The page rectangle of characters `start`..`end` of the open text box: a copy of the box with its
 * style, laid where it is, measured with a DOM range (the box's own text has no ranges).
 */
async function charSpan(start, end) {
  const rect = await board(
    ([start, end]) => {
      const field = document.querySelector('[data-testid="board-text-editor"]')
      if (!field) return null
      const cs = getComputedStyle(field)
      const mirror = document.createElement('div')
      for (const name of cs) mirror.style.setProperty(name, cs.getPropertyValue(name))
      Object.assign(mirror.style, { visibility: 'hidden', pointerEvents: 'none', overflow: 'hidden' })
      mirror.textContent = field.value
      field.parentNode.insertBefore(mirror, field)
      const range = document.createRange()
      range.setStart(mirror.firstChild, start)
      range.setEnd(mirror.firstChild, start + 1)
      const first = range.getBoundingClientRect()
      range.setStart(mirror.firstChild, end - 1)
      range.setEnd(mirror.firstChild, end)
      const last = range.getBoundingClientRect()
      mirror.remove()
      return { x0: first.left, y0: first.top + first.height / 2, x1: last.right, y1: last.top + last.height / 2 }
    },
    [start, end],
  )
  const offset = await page.$('#kit').then((node) => node.boundingBox())
  return rect && { x0: rect.x0 + offset.x, y0: rect.y0 + offset.y, x1: rect.x1 + offset.x, y1: rect.y1 + offset.y }
}
/** The open text box's selected text. */
const boxSelection = () =>
  board(() => {
    const field = document.querySelector('[data-testid="board-text-editor"]')
    return field ? field.value.slice(field.selectionStart, field.selectionEnd) : null
  })

const SENTENCE = 'Launch the beta to the first fifty teams in March'
const WORDS = 'fifty teams'
let note = null
let otherPage = null
let firstPage = null
let posted = null
/** The thread the commenter of step 7 posted. */
let commenters = null
let words = null
let sampleShapes = []

try {
  await openBoard(null)
  // A sticky note with a sentence below the sample's frame, and a second page.
  firstPage = (await inspect()).page
  const made = await agentRun(page, [{ command: 'element.add', params: { page: firstPage, elements: [{ kind: 'shape', shapeStyle: 'sticky', frame: { x: 160, y: 470, width: 300, height: 170 }, text: SENTENCE }] } }], false)
  note = made.completed[0].result.ids[0]
  const added = await hostRun(page, [{ command: 'page.add', params: { name: 'Later' } }])
  otherPage = added.completed[0]?.result?.id ?? added.completed[0]?.result?.page ?? null
  // The sample's two shapes, in its frame (for a menu on several elements).
  sampleShapes = []
  for (const id of await board(() => window.kitBoard.shown())) {
    if (id !== note && (await board((id) => window.kitBoard.parent(id), id)) !== null) sampleShapes.push(id)
  }
  await until(async () => (await board(() => window.kitBoard.shown())).includes(note), 100)
  await home()

  await step('1-select', ['H1'], 'Double-click the sticky note and drag over two of its words', async () => {
    const at = await centre(note)
    await page.mouse.dblclick(at.x, at.y)
    check(await until(async () => visible(textBox), 30), 'double-clicking the note does not open its text')
    await page.waitForTimeout(300)
    const start = SENTENCE.indexOf(WORDS)
    const span = await charSpan(start, start + WORDS.length)
    check(span, 'the text box cannot be measured')
    // The box opens with all its text selected, and a press inside a selection drags it: a click
    // first puts the caret down, as a person does.
    await page.mouse.click(span.x0 + 1, span.y0)
    await page.waitForTimeout(150)
    await page.mouse.move(span.x0 + 1, span.y0)
    await page.mouse.down()
    await page.mouse.move(span.x1 - 1, span.y1, { steps: 10 })
    await page.mouse.up()
    words = await boxSelection()
    const field = await boxOf(textBox)
    check(words && words.trim().length > 3, `no words are selected after the drag (${JSON.stringify(words)}; ${JSON.stringify({ span, field })})`)
    check(words === WORDS, `the drag selected ${JSON.stringify(words)}, not ${JSON.stringify(WORDS)}`)
  })

  await step('2-start', ['H3', 'H4', 'H1'], "Start a comment from the text box's bar beside the selected words", async () => {
    const button = kit.getByTestId('board-text-comment')
    let missing = null
    if (await visible(button)) await button.click()
    else {
      missing = "the text box's bar has no comment button (the shortcut was used to go on)"
      await page.keyboard.press(NEW_COMMENT_KEY)
      if (!(await until(async () => visible(composer), 20))) await panelNew()
    }
    check(await until(async () => visible(composer), 30), 'no comment field opened')
    await snap('field', true)
    const quote = newThread.locator('.kui-comment-quote')
    const shownQuote = (await until(async () => visible(quote), 20)) ? await quote.textContent() : null
    check(shownQuote === words, `the field does not show the quoted words (${JSON.stringify(shownQuote)})`)
    check(await until(async () => visible(pending), 20), 'the note is not marked while the comment is written')
    const mark = await boxOf(pending)
    const box = await screenBox(note)
    check(mark && overlaps(mark, box), `the mark is not on the note: ${JSON.stringify({ mark, box })}`)
    if (missing) throw new Check(missing, 'missing')
  })

  await step('3-posted', ['H1', 'H5'], 'Type a sentence and send it, then close the panel', async () => {
    const before = new Set((await threads()).map((t) => t.id))
    if (!(await visible(composer))) {
      const at = await centre(note)
      await page.mouse.click(at.x, at.y)
      await panelNew()
    }
    await send('Fifty is too many for the first week.')
    check(await until(async () => (await threads()).some((t) => !before.has(t.id))), 'the comment was not posted')
    posted = (await threads()).find((t) => !before.has(t.id))
    await showPanel(false)
    check(JSON.stringify(posted.anchor.ids) === JSON.stringify([note]), `the thread is not on the note: ${JSON.stringify(posted.anchor)}`)
    check(await until(async () => pinOnCorner(posted.id, note), 30), "no pin at the note's top-right corner")
    check(!(await visible(pending)), 'the place is still marked as pending after sending')
    check(posted.anchor.quote === words, `the thread does not carry the quoted words: ${JSON.stringify(posted.anchor)}`)
  })

  await step('4-mark-press', ['H6'], 'Press the pin', async () => {
    check(posted, 'no thread to press')
    await showPanel(false)
    await page.keyboard.press('Escape')
    check(await visible(marker(posted.id)), 'there is no pin to press', 'missing')
    await marker(posted.id).click()
    const beside = popover(posted.id)
    if (!(await until(async () => visible(beside), 20))) {
      const opened = await visible(panel)
      await snap('thread', true)
      throw new Check(opened ? 'the pin opens the panel, not the thread beside it' : 'pressing the pin shows nothing')
    }
    await snap('thread', true)
    const shown = await boxOf(beside)
    const box = await screenBox(note)
    check(!overlaps(shown, box), `the thread covers the note it is about: ${JSON.stringify({ thread: shown, note: box })}`)
    check((await beside.textContent()).includes('Fifty is too many for the first week.'), 'the thread beside the pin has not its comment')
    await page.keyboard.press('Escape')
    await until(async () => !(await visible(beside)), 20)
  })

  await step('5-panel-to-place', ['H7', 'H5'], 'Go to the other page, then select the thread in the panel with the mouse', async () => {
    check(posted, 'no thread to select')
    check(otherPage, 'the second page was not made')
    await kit.getByTestId(`board-page-tab-${otherPage}`).click()
    check(await until(async () => (await inspect()).page === otherPage, 30), 'the other page does not show')
    await snap('away')
    await showPanel(true)
    const row = panelRow(posted.id)
    check(await visible(row), 'the thread is not listed in the panel')
    await row.click()
    check(await until(async () => (await inspect()).page === firstPage, 40), 'selecting the thread does not bring its page back')
    check(
      await until(async () => {
        const pin = await pinAt(posted.id)
        const area = await kit.getByTestId('board-svg').boundingBox()
        return pin && pin.x > area.x && pin.x < area.x + area.width && pin.y > area.y && pin.y < area.y + area.height
      }, 40),
      'the pin is not in view after selecting the thread',
    )
    await snap('back', true)
    check((await marker(posted.id).first().getAttribute('data-selected')) !== null, 'the pin is not drawn stronger')
    check(JSON.stringify(await selection()) === JSON.stringify([note]), 'the note is not selected')
  })

  await step('6-edit-follows', ['H8'], 'Drag the note, resize it, then delete it', async () => {
    check(posted, 'no thread to follow')
    await showPanel(false)
    if ((await inspect()).page !== firstPage) {
      await kit.getByTestId(`board-page-tab-${firstPage}`).click()
      await until(async () => (await inspect()).page === firstPage, 30)
    }
    await home()
    // A drag.
    const from = await centre(note)
    await page.mouse.move(from.x, from.y)
    await page.mouse.down()
    for (let i = 1; i <= 10; i += 1) await page.mouse.move(from.x + 12 * i, from.y + 4 * i)
    await page.mouse.up()
    check(await until(async () => pinOnCorner(posted.id, note), 30), 'the pin does not follow the note when it is dragged')
    await snap('moved')
    // A resize by the bottom-right handle.
    const box = await screenBox(note)
    const handle = kit.locator('[data-handle="south-east"]').first()
    const grip = (await boxOf(handle)) ?? { x: box.x + box.width - 4, y: box.y + box.height - 4, width: 8, height: 8 }
    const before = await worldBox(note)
    await page.mouse.move(grip.x + grip.width / 2, grip.y + grip.height / 2)
    await page.mouse.down()
    for (let i = 1; i <= 8; i += 1) await page.mouse.move(grip.x + grip.width / 2 + 10 * i, grip.y + grip.height / 2 + 5 * i)
    await page.mouse.up()
    check(await until(async () => (await worldBox(note)).x1 > before.x1 + 40, 30), 'the note was not resized')
    check(await until(async () => pinOnCorner(posted.id, note), 30), 'the pin does not follow the resized corner')
    await snap('resized')
    // A board has no way to move an element to another page (a cut and paste makes a new
    // element, and `element.reparent` stays on the element's page), so there is no such move to follow.
    // Deleted: the thread stays, marked as having lost its place.
    const at = await centre(note)
    await page.mouse.click(at.x, at.y)
    await until(async () => JSON.stringify(await selection()) === JSON.stringify([note]), 20)
    await page.keyboard.press('Delete')
    check(await until(async () => (await threadOf(posted.id))?.orphaned === true), `with the note deleted the thread is not orphaned: ${JSON.stringify(await threadOf(posted.id))}`)
    check(!(await visible(marker(posted.id))), 'a pin is still drawn for a deleted note')
    await showPanel(true)
    check(await until(async () => visible(kit.locator(`[data-testid="board-comments-panel-thread"][data-thread="${posted.id}"][data-orphaned]`)), 30), 'the panel does not show the thread as having lost its place')
    await snap('gone', true)
    await showPanel(false)
    await kit.getByTestId('board-canvas').focus()
    await page.keyboard.press(`${mod}+z`)
    check(await until(async () => (await threadOf(posted.id))?.orphaned !== true), 'undo does not put the thread back on its note')
    check(await until(async () => pinOnCorner(posted.id, note), 30), 'undo does not bring the pin back')
  })

  // Saved now, for the next people to open.
  await kit.getByTestId('board-canvas').focus()
  await page.keyboard.press(`${mod}+s`)
  await until(async () => page.evaluate(() => window.devHost.changes.at(-1)?.dirty === false), 50)
  const kept = (await threads()).map(({ id, anchor, resolved, orphaned }) => ({ id, anchor, resolved, orphaned: orphaned === true }))

  await step('7-commenter', ['H9', 'H3'], 'Reopen as a person who may only comment; press the note, start a comment from its menu, send it', async () => {
    await openBoard('commenter')
    const at = await centre(note)
    await page.mouse.click(at.x, at.y)
    check(await until(async () => JSON.stringify(await selection()) === JSON.stringify([note]), 20), 'a person who may only comment cannot select the note')
    const row = await contextRow(at.x, at.y)
    await snap('menu')
    let missing = null
    if (row) await row.click()
    else {
      missing = "the note's menu has no New Comment row for a person who may only comment (the panel's New was used to go on)"
      await closeMenu()
      await panelNew()
    }
    check(await until(async () => visible(composer), 30), 'no comment field opened')
    check(await until(async () => visible(pending), 20), 'the note is not marked while the comment is written')
    const before = (await threads()).length
    await send('A commenter asks who picks the teams.')
    check(await until(async () => (await threads()).length === before + 1), 'the comment was not posted')
    const mine = (await threads()).find((t) => t.comments[0]?.body === 'A commenter asks who picks the teams.')
    commenters = mine ?? null
    await showPanel(false)
    check(mine && JSON.stringify(mine.anchor.ids) === JSON.stringify([note]), `the thread is not on the note: ${JSON.stringify(mine?.anchor)}`)
    // Open threads that start at one place have one pin, the first one's, with their count, and a
    // press on it shows them all (the shared comments, `markerProps`): the commenter's thread is on
    // the note, where the thread of step 3 may already be.
    const together = (await threads()).filter((t) => !t.resolved && placeOf(t.anchor) === placeOf(mine.anchor))
    const lead = together[0]
    check(await until(async () => visible(marker(lead.id)), 30), "the commenter's thread has no pin")
    check(await until(async () => pinOnCorner(lead.id, note), 30), "the commenter's pin is not at the note's top-right corner")
    if (together.length > 1) {
      const count = (await marker(lead.id).locator('.kui-comment-pin-face').first().textContent().catch(() => null))?.trim()
      check(count === String(together.length), `the note's pin does not count the commenter's thread (${JSON.stringify(count)}, ${together.length} threads there)`)
    }
    await marker(lead.id).click()
    check(await until(async () => (await popover(lead.id).textContent().catch(() => '')).includes('A commenter asks who picks the teams.'), 20), "pressing the note's pin does not show the commenter's thread")
    await snap('posted', true)
    await page.keyboard.press('Escape')
    await until(async () => !(await visible(popover(lead.id))), 20)
    // With nothing selected, New comment asks a commenter for a place too, and Escape cancels it.
    await pressEmpty()
    await panelNew()
    check(await until(async () => visible(placeMode), 20), 'New comment with nothing selected does not ask a commenter for a place')
    await page.keyboard.press('Escape')
    check(await until(async () => !(await visible(placeMode)) && !(await visible(composer)), 20), 'Escape does not cancel a commenter\'s place')
    await showPanel(false)
    // The menu on the empty board: a thread at the point pressed.
    const blank = await screen(1000, 520)
    const blankRow = await contextRow(blank.x, blank.y)
    if (blankRow) {
      await blankRow.click()
      check(await until(async () => visible(composer), 20), 'the empty board\'s New comment does not open the comment field')
      const mark = await boxOf(pending)
      check(mark && near(mark.x + mark.width / 2, blank.x, 14) && near(mark.y + mark.height / 2, blank.y, 14), `the point pressed is not marked: ${JSON.stringify({ mark, blank })}`)
      await snap('point')
      await cancelField()
      await showPanel(false)
    } else {
      await closeMenu()
      missing ??= 'the menu on the empty board has no New Comment row for a person who may only comment'
    }
    if (missing) throw new Check(missing, 'missing')
  })

  await step('8-reopen', ['H5', 'H8'], 'Reopen the saved board as its editor', async () => {
    await openBoard(null)
    const keptIds = new Set(kept.map((t) => t.id))
    const back = (await threads()).filter((t) => keptIds.has(t.id)).map(({ id, anchor, resolved, orphaned }) => ({ id, anchor, resolved, orphaned: orphaned === true }))
    check(JSON.stringify(back) === JSON.stringify(kept), `the threads differ after reopening: ${JSON.stringify(back)} != ${JSON.stringify(kept)}`)
    if (posted) check(await until(async () => pinOnCorner(posted.id, note), 30), "the pin is not at the note's corner after reopening")
    if (commenters) {
      const theirs = (await threads()).find((t) => t.id === commenters.id)
      check(theirs?.comments[0]?.body === 'A commenter asks who picks the teams.', "the commenter's thread is lost after reopening")
    }
  })

  await step('9-entries', ['H3'], "Start New Comment from the panel, the shortcut, the context menus and the selection's button", async () => {
    const entries = []
    const opened = async () => until(async () => visible(composer), 20)
    const selectNote = async () => {
      await showPanel(false)
      const at = await centre(note)
      await page.mouse.click(at.x, at.y)
      await until(async () => JSON.stringify(await selection()) === JSON.stringify([note]), 20)
      return at
    }
    // The panel's New.
    await selectNote()
    await panelNew()
    entries.push(['the panel New', (await opened()) ? null : 'the panel has no New'])
    await cancelField()
    // The shortcut.
    await selectNote()
    await kit.getByTestId('board-canvas').focus()
    await page.keyboard.press(NEW_COMMENT_KEY)
    entries.push(['the shortcut', (await opened()) ? null : `${NEW_COMMENT_KEY} does not start a comment`])
    await cancelField()
    // The menu on an element.
    const at = await selectNote()
    let row = await contextRow(at.x, at.y)
    await snap('menu', true)
    if (row) await row.click()
    entries.push(["the element's menu", row && (await opened()) ? null : "the element's menu has no New Comment"])
    await closeMenu()
    await cancelField()
    // The menu on several elements: they are all the thread's.
    await showPanel(false)
    await pressEmpty()
    const [a, b] = sampleShapes
    if (a && b) {
      const pa = await centre(a)
      const pb = await centre(b)
      await page.mouse.click(pa.x, pa.y)
      await page.keyboard.down('Shift')
      await page.mouse.click(pb.x, pb.y)
      await page.keyboard.up('Shift')
      await until(async () => (await selection()).length === 2, 20)
      row = await contextRow(pb.x, pb.y)
      if (row) await row.click()
      let note2 = row ? null : 'the menu on several elements has no New Comment'
      if (row && (await opened())) {
        const outlined = await kit.getByTestId('board-comment-pending').count()
        if (outlined < 2) note2 = `only ${outlined} of the 2 elements is marked while the comment is written`
      }
      entries.push(['the menu on several elements', note2])
      await closeMenu()
      await cancelField()
    }
    // The menu on the empty board: a thread at the point pressed.
    await showPanel(false)
    await pressEmpty()
    const blank = await screen(1000, 520)
    row = await contextRow(blank.x, blank.y)
    if (row) await row.click()
    let blankNote = row ? null : 'the menu on the empty board has no New Comment'
    if (row) {
      if (!(await opened())) blankNote = 'the menu on the empty board does not start a comment'
      else {
        const mark = await boxOf(pending)
        if (!mark || !near(mark.x + mark.width / 2, blank.x, 14) || !near(mark.y + mark.height / 2, blank.y, 14)) blankNote = `the point pressed is not marked: ${JSON.stringify({ mark, blank })}`
      }
    }
    entries.push(['the menu on the empty board', blankNote])
    await closeMenu()
    await cancelField()
    // The selection's button.
    await selectNote()
    const button = kit.getByTestId('board-selection-bar-comment')
    if (await visible(button)) {
      await button.click()
      entries.push(["the selection's button", (await opened()) ? null : "the selection's button does not start a comment"])
      await cancelField()
    } else entries.push(["the selection's button", "the selection's bar has no comment button"])
    await showPanel(false)
    for (const [name, why] of entries) console.log(`  ${why ? 'FAIL' : 'PASS'} ${which} 9-entries ${name}${why ? ` - ${why}` : ''}`)
    const failed = entries.filter(([, why]) => why)
    check(!failed.length, failed.map(([, why]) => why).join('; '))
  })

  let pointed = null
  await step('10-nothing', ['H2', 'H4', 'H5'], 'With nothing selected, New Comment, Escape; again, then press a place on the board and send', async () => {
    await showPanel(false)
    await pressEmpty()
    const before = (await threads()).length
    await panelNew()
    const armed = await until(async () => visible(placeMode), 20)
    await snap('place')
    if (!armed) {
      if (await visible(composer)) {
        await send('Nothing was selected.')
        await until(async () => (await threads()).length > before, 20)
        const made = (await threads()).at(-1)
        throw new Check(`New Comment with nothing selected does not ask for a place: the thread went to ${JSON.stringify(made?.anchor ?? null)}`)
      }
      throw new Check('New Comment with nothing selected does nothing')
    }
    await page.keyboard.press('Escape')
    check(await until(async () => !(await visible(placeMode)), 20), 'Escape does not cancel pressing a place')
    check(!(await visible(composer)), 'Escape leaves the comment field open')
    check((await threads()).length === before, 'Escape left a thread')
    await kit.getByTestId('board-canvas').focus()
    await page.keyboard.press(NEW_COMMENT_KEY)
    check(await until(async () => visible(placeMode), 20), 'New Comment does not ask for a place again')
    const spot = await screen(780, 450)
    await page.mouse.click(spot.x, spot.y)
    check(await until(async () => visible(composer), 20), 'pressing a place does not open the comment field')
    check(await until(async () => visible(pending), 20), 'the place pressed is not marked while the comment is written')
    await snap('pending')
    await send('Leave this corner empty.')
    check(await until(async () => (await threads()).length === before + 1), 'the comment was not posted')
    pointed = (await threads()).at(-1)
    const expected = await world(spot.x, spot.y)
    check(pointed.anchor.page === firstPage && !pointed.anchor.ids?.length && near(pointed.anchor.point?.x, expected.x, 3) && near(pointed.anchor.point?.y, expected.y, 3), `the thread is not at the pressed place: ${JSON.stringify(pointed.anchor)} for ${JSON.stringify(expected)}`)
    check(await until(async () => visible(marker(pointed.id)), 20), 'the place has no pin')
    const pin = await pinAt(pointed.id)
    check(near(pin.x, spot.x, 3) && near(pin.y, spot.y, 3), `the pin is not at the place pressed: ${JSON.stringify({ pin, spot })}`)
    await snap('posted', true)
    // Resolved: no pin, unless it is the thread selected in the panel.
    await showPanel(true)
    await panelRow(pointed.id).click()
    await panelRow(pointed.id).getByTestId('board-comments-panel-thread-resolve').click()
    check(await until(async () => (await threadOf(pointed.id))?.resolved === true), 'the thread was not resolved')
    if (posted) await panelRow(posted.id).click()
    check(await until(async () => !(await visible(marker(pointed.id))), 20), 'a resolved thread keeps its pin')
    await panelRow(pointed.id).click()
    check(await until(async () => visible(marker(pointed.id)), 20), 'a resolved thread selected in the panel shows no pin')
    await snap('resolved-selected')
  })

  await step('11-keyboard', ['H10'], 'After sending, and after Escape in the field, the next key goes to the board', async () => {
    await showPanel(false)
    const at = await centre(note)
    await page.mouse.click(at.x, at.y)
    await until(async () => JSON.stringify(await selection()) === JSON.stringify([note]), 20)
    await kit.getByTestId('board-canvas').focus()
    await page.keyboard.press(NEW_COMMENT_KEY)
    check(await until(async () => visible(composer), 20), 'no comment field opened')
    await send('Check the keyboard.')
    await page.waitForTimeout(400)
    const where = () =>
      board(() => {
        const now = document.activeElement
        if (!now || now === document.body) return 'none'
        return now.closest('[data-testid="board-comments-panel"]') ? 'panel' : now.closest('[data-testid="board-canvas"]') || now.getAttribute('data-testid') === 'board-canvas' ? 'board' : now.getAttribute('data-testid') ?? now.tagName
      })
    let was = (await worldBox(note)).x0
    await page.keyboard.press('ArrowRight')
    const afterSend = await until(async () => (await worldBox(note)).x0 !== was, 15)
    if (!afterSend) {
      const focus = await where()
      if (!sdkNext) skip('after sending, the next key goes to the board', `the keyboard is in ${focus}: the installed @kition/base does not give it back (H10)`)
      else throw new Check(`after sending, Right Arrow does not reach the board (the keyboard is in ${focus})`)
    }
    await kit.getByTestId('board-canvas').focus()
    await page.keyboard.press(NEW_COMMENT_KEY)
    check(await until(async () => visible(composer), 20), 'no comment field opened the second time')
    await page.keyboard.press('Escape')
    await page.waitForTimeout(300)
    check(!(await visible(composer)), 'Escape does not close the comment field')
    was = (await worldBox(note)).x0
    await page.keyboard.press('ArrowLeft')
    const afterEscape = await until(async () => (await worldBox(note)).x0 !== was, 15)
    if (!afterEscape) {
      const focus = await where()
      if (!sdkNext) skip('after Escape, the next key goes to the board', `the keyboard is in ${focus}: the installed @kition/base does not give it back (H10)`)
      else throw new Check(`after Escape, Left Arrow does not reach the board (the keyboard is in ${focus})`)
    }
  })

  await step('12-viewer', ['H9', 'H5', 'H6'], 'Reopen as a person who may only view: see the pins, open a thread, no New', async () => {
    await kit.getByTestId('board-canvas').focus()
    await page.keyboard.press(`${mod}+s`)
    await until(async () => page.evaluate(() => window.devHost.changes.at(-1)?.dirty === false), 50)
    await openBoard('viewer')
    const first = (await threads()).find((t) => !t.orphaned && !t.resolved && t.anchor.ids?.includes(note))
    check(first, 'no thread to open')
    check(await until(async () => visible(marker(first.id)), 30), 'a viewer sees no pins')
    await marker(first.id).click()
    check(await until(async () => (await visible(popover(first.id))) || (await visible(panel)), 20), 'pressing a pin shows no thread')
    await snap('thread', true)
    check(await visible(popover(first.id)), 'the pin opens the panel, not the thread beside it')
    await page.keyboard.press('Escape')
    await showPanel(true)
    check(!(await visible(kit.getByTestId('board-comments-panel-new'))) && !(await visible(kit.getByTestId('board-comments-panel-empty-new'))), 'a viewer has New in the panel')
    await showPanel(false)
    await kit.getByTestId('board-canvas').focus()
    await page.keyboard.press(NEW_COMMENT_KEY)
    await page.waitForTimeout(500)
    check(!(await visible(composer)) && !(await visible(placeMode)), 'the shortcut starts a comment for a viewer')
  })
} catch (error) {
  console.log(`FAIL ${which} setup - ${error?.stack ?? error}`)
  steps.push({ id: 'setup', rule: [], title: 'Prepare the board', status: 'fail', note: String(error?.message ?? error).split('\n')[0] })
} finally {
  await browser.close()
  await server.close()
}
if (record) writeFileSync(join(record, 'result.json'), `${JSON.stringify({ kit: 'board', browser: which, commit, steps, ...(errors.length ? { errors } : {}) }, null, 2)}\n`)
if (errors.length) console.log(`FAIL ${which} page errors - ${errors.join('; ')}`)
const failed = steps.filter((s) => s.status !== 'pass')
console.log(`${which}: comments by hand ${failed.length || errors.length ? `${failed.length} steps not passing` : 'passed'}`)
process.exit(!record && (failed.length || errors.length) ? 1 : 0)

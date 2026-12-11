// Comments on a board, through the development host: node tests/comments.mjs [chromium|webkit].
// The person selects an element and starts a thread from the frame's comments panel; the thread is
// pinned to the element (its top-right corner) and the pin follows the element when it is dragged;
// a reply, resolve (the pin goes) and reopen (it comes back); the board saved and opened again shows
// the thread and its pin; a comment deleted, then the thread with its last comment. A person who may
// only comment (`?role=commenter`) starts a thread on an element of the read-only board, written as
// them, while the board's content stays as it was.
// Needs the engine and fonts built into public/ (pnpm run engine). Run it with no HTTP proxy set.
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const context = await browser.newContext({ viewport: { width: 1440, height: 900 } })
context.setDefaultTimeout(10000)
const page = await context.newPage()
const mod = (await page.evaluate(() => /Mac|iPhone|iPad/i.test(navigator.platform))) ? 'Meta' : 'Control'
const errors = []
let failures = 0
page.on('pageerror', (error) => {
  errors.push(error.message)
  console.log(`ERROR ${error.message}`)
})
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}${detail ? ` - ${detail}` : ''}`)
}
const until = async (check, tries = 100) => {
  for (let i = 0; i < tries; i += 1) {
    if (await check().catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}
const kit = page.frameLocator('#kit')
const frame = async () => (await page.$('#kit')).contentFrame()
const board = async (fn, arg) => (await frame()).evaluate(fn, arg)
const ai = (steps) => page.evaluate(async (steps) => window.devHost.connection().ai.run(steps, false), steps)
const inspect = async () => {
  const answer = await page.evaluate(async () => window.devHost.connection().ai.inspect())
  return answer.details ?? answer
}
const threads = async () => (await ai([{ command: 'comment.list', params: {} }])).completed[0].result.threads
const shown = () => board(() => window.kitBoard.shown())
/** The page point of board point (x, y). */
const screen = async (x, y) => {
  const box = await kit.getByTestId('board-svg').boundingBox()
  const v = await board(() => window.kitBoard.viewport())
  return { x: box.x + (x - v.x) * v.zoom, y: box.y + (y - v.y) * v.zoom }
}
const boxOf = (id) => board((id) => window.kitBoard.worldBox(id), id)
const centre = async (id) => {
  const b = await boxOf(id)
  return screen((b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2)
}
const near = (a, b, by = 3) => Math.abs(a - b) <= by
/** Where a thread's pin points (its bottom-left corner), in page pixels; null without a pin. */
const pinAt = async (thread) => {
  const pin = kit.getByTestId(`board-comment-marker-${thread}`)
  if ((await pin.count()) === 0) return null
  const box = await pin.boundingBox()
  return box ? { x: box.x, y: box.y + box.height } : null
}
async function opened(query = '') {
  await page.goto(`${origin}/dev.html${query}`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
  await (await frame()).waitForFunction(() => window.kitBoard != null, null, { timeout: 60000 })
  return until(async () => (await shown()).length > 0, 200)
}
const panel = () => kit.getByTestId('board-comments-panel')
async function openPanel() {
  if ((await panel().count()) === 0) await kit.getByTestId('board-comments').click()
  return until(async () => (await panel().count()) === 1)
}

try {
  step('the board opens', await opened())
  // A shape of its own on the shown page, in view.
  const shownPage = (await inspect()).page
  const made = await ai([{ command: 'element.add', params: { page: shownPage, elements: [{ kind: 'shape', frame: { x: -2000, y: -2000, width: 160, height: 100 }, text: 'Idea' }] } }])
  const shape = made.completed[0].result.ids[0]
  await until(async () => (await shown()).includes(shape))
  await board(() => window.kitBoard.setViewport({ x: -2100, y: -2100, zoom: 1 }))
  step('the comments button is in the top bar', (await kit.getByTestId('board-comments').count()) === 1)

  // Add: the shape selected, a new thread from the panel goes on it.
  const at = await centre(shape)
  await page.mouse.click(at.x, at.y)
  step('the shape is selected', await until(async () => JSON.stringify(await board(() => window.kitBoard.selection())) === JSON.stringify([shape])))
  step('the comments panel opens', await openPanel())
  const start = (await kit.getByTestId('board-comments-panel-new').count()) ? kit.getByTestId('board-comments-panel-new') : kit.getByTestId('board-comments-panel-empty-new')
  await start.click()
  const input = kit.getByTestId('board-comments-panel-composer-input')
  step('a new thread asks for its text', await until(async () => (await input.count()) === 1))
  await input.fill('Why this shape?')
  await kit.getByTestId('board-comments-panel-composer-send').click()
  step('the engine holds the thread', await until(async () => (await threads()).length === 1))
  let [thread] = await threads()
  step('anchored to the shape on its page', JSON.stringify(thread.anchor.ids) === JSON.stringify([shape]) && thread.anchor.page === shownPage && thread.page === shownPage, JSON.stringify(thread.anchor))
  step('with its text', thread.comments.length === 1 && thread.comments[0].body === 'Why this shape?', JSON.stringify(thread.comments))
  step('the panel lists it', await until(async () => (await panel().textContent()).includes('Why this shape?')))

  // The pin: at the shape's top-right corner.
  const corner = async () => {
    const b = await boxOf(shape)
    return screen(b.x1, b.y0)
  }
  step('the pin shows', await until(async () => (await pinAt(thread.id)) !== null))
  {
    const pin = await pinAt(thread.id)
    const spot = await corner()
    step('at the shape\'s top-right corner', pin && near(pin.x, spot.x) && near(pin.y, spot.y), JSON.stringify({ pin, spot }))
  }

  // Reply.
  await kit.getByTestId('board-comments-panel-thread-body').first().click()
  const reply = kit.getByTestId('board-comments-panel-thread-reply-input').first()
  step('the thread takes a reply', await until(async () => (await reply.count()) === 1))
  await reply.fill('Because it reads well.')
  await kit.getByTestId('board-comments-panel-thread-reply-send').first().click()
  step('the reply is in the thread', await until(async () => (await threads())[0]?.comments.length === 2))
  step('after the first comment', (await threads())[0].comments[1].body === 'Because it reads well.')

  // The pin follows the shape dragged by the person.
  {
    const before = await boxOf(shape)
    const from = await centre(shape)
    await page.mouse.move(from.x, from.y)
    await page.mouse.down()
    for (let i = 1; i <= 10; i += 1) await page.mouse.move(from.x + 24 * i, from.y + 12 * i)
    await page.mouse.up()
    step('the shape moved', await until(async () => {
      const b = await boxOf(shape)
      return near(b.x0 - before.x0, 240, 2) && near(b.y0 - before.y0, 120, 2)
    }), JSON.stringify(await boxOf(shape)))
    step('the pin follows it', await until(async () => {
      const pin = await pinAt(thread.id)
      const spot = await corner()
      return pin && near(pin.x, spot.x) && near(pin.y, spot.y)
    }), JSON.stringify({ pin: await pinAt(thread.id), spot: await corner() }))
    ;[thread] = await threads()
    step('and the anchor still names the shape', JSON.stringify(thread.anchor.ids) === JSON.stringify([shape]) && !thread.orphaned)
  }

  // Resolve: the pin goes; reopen: it comes back.
  await kit.getByTestId('board-comments-panel-thread-resolve').first().click()
  step('resolve marks the thread resolved', await until(async () => (await threads())[0]?.resolved === true))
  step('a resolved thread has no pin', await until(async () => (await pinAt(thread.id)) === null))
  await kit.getByTestId('board-comments-panel-filter-all').click().catch(() => undefined)
  await kit.getByTestId('board-comments-panel-thread-body').first().click()
  await kit.getByTestId('board-comments-panel-thread-resolve').first().click()
  step('reopen marks it open', await until(async () => (await threads())[0]?.resolved === false))
  step('and its pin is back', await until(async () => (await pinAt(thread.id)) !== null))

  // Saved and opened again: the thread and its pin are there.
  await kit.getByTestId('board-canvas').focus()
  await page.keyboard.press(`${mod}+s`)
  step('the board is saved', await until(async () => page.evaluate(() => window.devHost.changes.at(-1)?.dirty === false)))
  await page.evaluate(() => window.devHost.reload())
  await (await frame()).waitForFunction(() => window.kitBoard != null, null, { timeout: 60000 })
  step('reopened, the board keeps the thread', await until(async () => {
    const [kept] = await threads()
    return kept?.id === thread.id && kept.comments.map((comment) => comment.body).join('|') === 'Why this shape?|Because it reads well.'
  }, 200))
  await until(async () => (await shown()).includes(shape), 200)
  await board(() => window.kitBoard.setViewport({ x: -2100, y: -2100, zoom: 1 }))
  step('reopened, its pin shows on the shape', await until(async () => {
    const pin = await pinAt(thread.id)
    const spot = await corner()
    return pin && near(pin.x, spot.x) && near(pin.y, spot.y)
  }, 200))
  step('reopened, the panel shows the thread', (await openPanel()) && (await until(async () => (await panel().textContent()).includes('Why this shape?'))))

  // Delete: the reply, then the thread with its last comment.
  await kit.getByTestId('board-comments-panel-thread-body').first().click()
  const deletes = kit.getByTestId('board-comments-panel-thread-delete')
  step('the person may delete their comments', await until(async () => (await deletes.count()) === 2))
  await deletes.nth(1).click()
  step('the reply is deleted', await until(async () => (await threads())[0]?.comments.length === 1))
  await kit.getByTestId('board-comments-panel-thread-body').first().click().catch(() => undefined)
  await until(async () => (await deletes.count()) === 1)
  await deletes.first().click()
  step('deleting the last comment deletes the thread', await until(async () => (await threads()).length === 0))
  step('its pin goes', await until(async () => (await pinAt(thread.id)) === null))
  step('the shape stays', (await shown()).includes(shape))

  // A person who may only comment: the board is read-only, a thread on an element is theirs.
  step('opens as a commenter', await opened('?role=commenter'))
  // A click on an element selects it (a viewer's selection, to comment on).
  const ids = await shown()
  let first = null
  for (const id of ids) if ((await board((id) => window.kitBoard.parent(id), id)) === null && (await boxOf(id))) first ??= id
  await board((id) => {
    const b = window.kitBoard.worldBox(id)
    window.kitBoard.setViewport({ x: b.x0 - 200, y: b.y0 - 200, zoom: 1 })
  }, first)
  const spot = await centre(first)
  await page.mouse.click(spot.x, spot.y)
  step('the commenter selects an element', await until(async () => (await board(() => window.kitBoard.selection())).length === 1))
  const [target] = await board(() => window.kitBoard.selection())
  const before = JSON.stringify(await ai([{ command: 'edit.copy', params: { ids: [target] } }]).then((answer) => answer.completed[0].result.elements))
  step('the commenter has the comments panel', await openPanel())
  const begin = (await kit.getByTestId('board-comments-panel-new').count()) ? kit.getByTestId('board-comments-panel-new') : kit.getByTestId('board-comments-panel-empty-new')
  await begin.click()
  await until(async () => (await input.count()) === 1)
  await input.fill('A commenter\'s question')
  await kit.getByTestId('board-comments-panel-composer-send').click()
  step('the commenter\'s thread is written', await until(async () => (await threads()).some((item) => item.comments[0]?.body === 'A commenter\'s question')))
  const theirs = (await threads()).find((item) => item.comments[0]?.body === 'A commenter\'s question')
  step('on the element, written as the commenter', theirs && JSON.stringify(theirs.anchor.ids) === JSON.stringify([target]) && theirs.comments[0].author === 'dev-commenter', JSON.stringify(theirs))
  step('its pin shows', await until(async () => (await pinAt(theirs.id)) !== null))
  await kit.getByTestId('board-canvas').focus()
  await page.keyboard.press('Delete')
  await page.waitForTimeout(300)
  const after = JSON.stringify(await ai([{ command: 'edit.copy', params: { ids: [target] } }]).then((answer) => answer.completed[0].result.elements))
  step('the element itself stays as it was', after === before && (await shown()).includes(target))
} catch (error) {
  step('ran to the end', false, error instanceof Error ? error.stack : String(error))
}

step('no page errors', errors.length === 0, errors.join(' | '))
await browser.close()
await server.close()
console.log(failures ? `${which}: ${failures} failed` : `${which}: all passed`)
process.exit(failures ? 1 : 0)

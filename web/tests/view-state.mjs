// The person's view of a board kept by the host (`?view-state=1`, Kit UI protocol section 7n):
// node tests/view-state.mjs [chromium|webkit]. The person shows a second page and pans and zooms;
// a second after the view rests the host keeps `{ v: 1, page, camera }` (never in the file).
// Opened again, the board shows that page with that camera before anything else; a camera far
// from everything comes back kept to the page's content; a remembered page the file no longer has
// leaves the first page shown, its content fitted. A person who may only read keeps a view too.
// Needs the engine and fonts built into public/ (pnpm run engine). Run it with no HTTP proxy set.
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const context = await browser.newContext({ viewport: { width: 1280, height: 800 } })
context.setDefaultTimeout(10000)
const page = await context.newPage()
const mod = (await page.evaluate(() => /Mac|iPhone|iPad/i.test(navigator.platform))) ? 'Meta' : 'Control'
const errors = []
let failures = 0
page.on('pageerror', (error) => errors.push(error.message))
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
const viewport = () => board(() => window.kitBoard.viewport())
const near = (a, b, by = 0.5) => Math.abs(a - b) <= by
/** The view state the host keeps for the open board. */
const kept = () =>
  page.evaluate(() => {
    const path = [...window.devHost.files.keys()].find((name) => name.endsWith('.kboard'))
    return window.devHost.history.viewState(path).state
  })
const ready = async () => {
  await (await frame()).waitForFunction(() => window.kitBoard != null, null, { timeout: 60000 })
  return until(async () => (await board(() => window.kitBoard.shown().length)) > 0, 200)
}
async function save() {
  await kit.getByTestId('board-canvas').focus()
  await page.keyboard.press(`${mod}+s`)
  return until(async () => page.evaluate(() => window.devHost.changes.at(-1)?.dirty === false))
}

try {
  await page.goto(`${origin}/dev.html?view-state=1`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
  step('the board opens', await ready())
  const first = (await inspect()).page
  const original = await page.evaluate(() => {
    const path = [...window.devHost.files.keys()].find((name) => name.endsWith('.kboard'))
    return Array.from(new Uint8Array(window.devHost.files.get(path).bytes))
  })

  // A second page with a shape, saved; the person shows it, pans and zooms.
  const second = (await ai([{ command: 'page.add', params: { name: 'Second' } }])).completed[0].result.id
  await ai([{ command: 'element.add', params: { page: second, elements: [{ kind: 'shape', frame: { x: 800, y: 600, width: 200, height: 120 }, text: 'There' }] } }])
  step('the new page is saved', await save())
  await kit.getByTestId(`board-page-tab-${second}`).click()
  step('the person shows the second page', await until(async () => (await inspect()).page === second))
  await until(async () => (await board(() => window.kitBoard.shown().length)) === 1)
  const size = await viewport()
  // The middle of the view on the shape: kept as it is when it comes back.
  const camera = { x: 900 - size.width / 1.5 / 2, y: 660 - size.height / 1.5 / 2, zoom: 1.5 }
  await board((camera) => window.kitBoard.setViewport(camera), camera)
  step('the host keeps the page and the camera once the view rests', await until(async () => {
    const state = await kept()
    return state?.v === 1 && state.page === second && near(state.camera?.x, camera.x) && near(state.camera?.y, camera.y) && near(state.camera?.zoom, 1.5, 1e-6)
  }, 50), JSON.stringify(await kept()))
  step('the file is not changed by the view', await until(async () => page.evaluate(() => window.devHost.changes.at(-1)?.dirty === false)))

  // Opened again: the page and the camera come back.
  await page.evaluate(() => window.devHost.reload())
  step('the board opens again', await ready())
  step('on the page the person showed', await until(async () => (await inspect()).page === second), (await inspect()).page)
  {
    const v = await viewport()
    step('with the camera they left', near(v.x, camera.x) && near(v.y, camera.y) && near(v.zoom, 1.5, 1e-6), JSON.stringify({ v, camera }))
  }

  // A camera far from everything comes back kept to the page's content.
  await board(() => window.kitBoard.setViewport({ x: 50000, y: -40000, zoom: 1 }))
  await until(async () => (await kept())?.camera?.x === 50000, 50)
  await page.evaluate(() => window.devHost.reload())
  step('the board opens a third time', await ready())
  step('on the same page', await until(async () => (await inspect()).page === second))
  {
    const v = await viewport()
    const middle = { x: v.x + v.width / v.zoom / 2, y: v.y + v.height / v.zoom / 2 }
    // The content as drawn: the shape's box and its outline's width.
    step('its view kept to the content', v.zoom === 1 && middle.x >= 800 - 4 && middle.x <= 1000 + 4 && middle.y >= 600 - 4 && middle.y <= 720 + 4, JSON.stringify({ v, middle }))
  }

  // The file without the second page (as another program saved it): the first page is shown.
  await page.evaluate((bytes) => window.devHost.reopenChanged(new Uint8Array(bytes).buffer), original)
  step('the board opens without the second page', await ready())
  step('the remembered page is gone: the first page shows', await until(async () => (await inspect()).page === first && (await inspect()).pages.length === 1), JSON.stringify((await inspect()).page))
  {
    const v = await viewport()
    step('with its content in view, not the camera of the page that went', !(near(v.x, camera.x) && near(v.zoom, 1.5, 1e-6)), JSON.stringify(v))
  }
  step('and the host keeps the page shown now', await until(async () => (await kept())?.page === first, 50), JSON.stringify(await kept()))

  // A person who may only read keeps a view too.
  await page.goto(`${origin}/dev.html?view-state=1&role=viewer`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
  step('a viewer opens the board', await ready())
  await board(() => window.kitBoard.setViewport({ x: 10, y: 20, zoom: 0.5 }))
  step('the viewer\'s view is kept', await until(async () => {
    const state = await kept()
    return state?.camera?.x === 10 && state.camera.y === 20 && state.camera.zoom === 0.5
  }, 50), JSON.stringify(await kept()))
} catch (error) {
  step('ran to the end', false, error instanceof Error ? error.stack : String(error))
}

step('no page errors', errors.length === 0, errors.join(' | '))
await browser.close()
await server.close()
console.log(failures ? `${which}: ${failures} failed` : `${which}: all passed`)
process.exit(failures ? 1 : 0)

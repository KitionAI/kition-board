// A file card whose file is gone, in a real browser through the development host, which says whether a file
// exists: node tests/card-file.mjs [chromium|webkit]
// The panel of the selected card says that its file was not found, also when the host answers late, and no
// longer once the host cannot tell or the card points at a file that is there; and nothing on a board that is
// not in the workspace. Needs the engine built into public/ (pnpm run engine). Run it with no HTTP proxy set.
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const page = await (await browser.newContext({ viewport: { width: 1280, height: 900 } })).newPage()
page.setDefaultTimeout(10000)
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

// What the host sends the kit: its answers about files `window.answerAfter` ms late, or refused with
// `window.refuses`; and, with `outside=1`, no word that it keeps the board's links, as of a board outside the workspace.
await page.addInitScript(() => {
  const outside = new URLSearchParams(location.search).get('outside') === '1'
  const post = MessagePort.prototype.postMessage
  MessagePort.prototype.postMessage = function (message, ...rest) {
    if (outside && message?.method === 'ui/initialize') {
      const capabilities = message.params.capabilities.filter((name) => name !== 'links')
      return post.call(this, { ...message, params: { ...message.params, capabilities } }, ...rest)
    }
    if (typeof message?.result?.exists !== 'boolean') return post.call(this, message, ...rest)
    const { result, ...answer } = message
    const sent = window.refuses ? { ...answer, error: { code: -32000, message: 'the file is not readable', data: { reason: 'not-allowed' } } } : { ...answer, result }
    setTimeout(() => post.call(this, sent, ...rest), window.answerAfter ?? 0)
  }
})

try {
  await page.goto(`${origin}/dev.html?modes=classic&locale=en-US&describe=1`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
  const kit = page.frameLocator('#kit')
  const frame = await (await page.$('#kit')).contentFrame()
  await frame.waitForFunction(() => window.kitBoard != null, null, { timeout: 60000 })
  const write = (name) => page.evaluate((name) => window.devHost.files.set(name, { bytes: new TextEncoder().encode('# Plan').buffer, version: 1 }), name)
  const remove = (name) => page.evaluate((name) => window.devHost.files.delete(name), name)
  const asked = (name) => page.evaluate((name) => window.devHost.describes.filter((path) => path === name).length, name)
  const selection = () => frame.evaluate(() => window.kitBoard.selection())
  const target = kit.getByTestId('board-card-target')
  const missing = kit.getByTestId('board-card-missing')

  // The host's picker gives the only file it can.
  await write('Notes/Plan.md')
  await kit.locator('.kui-tool-rail [data-testid="board-tool-card"]').click()
  step('a card for the picked file is selected', await until(async () => (await target.textContent()).includes('Notes/Plan.md')))
  const [card] = await selection()
  step('the host is asked about its file', await until(async () => (await asked('Notes/Plan.md')) > 0))
  await page.waitForTimeout(300)
  step('a card whose file is there says nothing', (await missing.count()) === 0)

  await page.keyboard.press('Escape')
  await until(async () => (await selection()).length === 0)
  await remove('Notes/Plan.md')
  const at = await frame.evaluate((id) => {
    const [box, view] = [window.kitBoard.worldBox(id), window.kitBoard.viewport()]
    return { x: ((box.x0 + box.x1) / 2 - view.x) * view.zoom, y: ((box.y0 + box.y1) / 2 - view.y) * view.zoom }
  }, card)
  const canvas = await kit.getByTestId('board-svg').boundingBox()
  // The answer comes when everything else of the selection is drawn.
  await page.evaluate(() => { window.answerAfter = 1000 })
  await page.mouse.click(canvas.x + at.x, canvas.y + at.y)
  step('the card is selected again', await until(async () => (await selection())[0] === card), JSON.stringify(await selection()))
  step('its panel says that the file was not found', await until(async () => (await missing.textContent()).includes('was not found')), await target.textContent())

  await page.evaluate(() => { window.answerAfter = 0; window.refuses = true })
  await page.keyboard.press('ArrowRight')
  step('and nothing once the host cannot tell', await until(async () => (await missing.count()) === 0))
  await page.evaluate(() => { window.refuses = false })
  await page.keyboard.press('ArrowRight')
  step('and says so again when it can', await until(async () => (await missing.count()) === 1))

  await write('Notes/Other.md')
  await kit.getByTestId('board-card-retarget').click()
  await until(async () => (await target.textContent()).includes('Notes/Other.md'))
  step('and no longer once the card has a file that is there', await until(async () => (await missing.count()) === 0), await target.textContent())

  // A board outside the workspace names a file beside itself, which the host looks for in the workspace.
  await page.goto(`${origin}/dev.html?modes=classic&locale=en-US&describe=1&outside=1`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
  await write('Notes/Plan.md')
  await kit.locator('.kui-tool-rail [data-testid="board-tool-card"]').click()
  step('outside the workspace, a card for the picked file is selected', await until(async () => (await target.textContent()).includes('Notes/Plan.md')))
  await remove('Notes/Plan.md')
  await page.keyboard.press('ArrowRight')
  await page.waitForTimeout(500)
  step('nothing is said of its file, which the host is not asked for', (await missing.count()) === 0 && (await asked('Notes/Plan.md')) === 0)
  step('no page errors', errors.length === 0, errors.join(' | '))
} catch (error) {
  failures += 1
  console.log(`FAIL ${error.stack ?? error}`)
} finally {
  await browser.close()
  await server.close()
}
console.log(failures ? `${failures} failed (${which})` : `all passed (${which})`)
process.exit(failures ? 1 : 0)

// Korean on a board in a real browser, through the development host: node tests/korean.mjs [chromium|webkit]
// The editor serves Nanum Gothic and the engine asks for it once a board's text has a character
// Inter and Droid Sans Fallback lack: a board without Korean never loads it; the text drawn before
// it came is drawn again in it, at the width the engine laid it out. Needs the engine and fonts
// built into public/ (pnpm run engine). Run it with no HTTP proxy set.
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { hostRun, pageIdentities } from './agent-ids.mjs'
import { readFileSync } from 'node:fs'

const which = process.argv[2] ?? 'chromium'
const NANUM = JSON.parse(readFileSync(new URL('../../resources.lock.json', import.meta.url), 'utf8')).files.find((file) => file.path.endsWith('/NanumGothic-Regular.ttf'))
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
// Without hinting, headless Chromium on Linux gives the fonts' own advances, as on macOS.
const browser = await (which === 'webkit' ? webkit.launch() : chromium.launch({ args: process.platform === 'linux' ? ['--font-render-hinting=none'] : [] }))
const page = await (await browser.newContext({ viewport: { width: 1280, height: 900 } })).newPage()
const errors = []
let failures = 0
const served = []
page.on('pageerror', (error) => errors.push(error.message))
page.context().on('response', (response) => {
  if (response.url().endsWith(`/resources/fonts/${NANUM.sha256}.ttf`)) served.push(response.status())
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

try {
  await page.goto(`${origin}/dev.html?modes=classic`)
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
  const frame = await (await page.$('#kit')).contentFrame()
  await frame.waitForFunction(() => window.kitBoard != null, null, { timeout: 60000 })
  await frame.evaluate(() => document.fonts.ready)
  await page.waitForTimeout(500)
  step('a board without Korean does not load the Korean font', served.length === 0, JSON.stringify(served))

  const [shown] = await pageIdentities(page)
  const added = await hostRun(page, [
    { command: 'element.add', params: { page: shown, elements: [{ kind: 'shape', frame: { x: 0, y: 400, width: 240, height: 100 }, text: '한국어 보드' }] } },
  ])
  const id = added.completed[0].result.ids[0]
  const family = () =>
    frame.evaluate((id) => {
      const node = document.querySelector(`[data-testid="board-svg"] [data-id="${id}"] text`)
      return node ? getComputedStyle(node).fontFamily : ''
    }, id)
  step('the label is drawn again in the Korean font once it came', await until(async () => (await family()).includes('NanumGothic')), await family())
  step('the editor serves the font', served.length > 0 && served.every((status) => status === 200 || status === 304), JSON.stringify(served))
  step(
    'the page draws with it',
    await until(() => frame.evaluate(() => [...document.fonts].some((face) => face.family.replaceAll('"', '') === 'NanumGothic' && face.status === 'loaded'))),
  )
  const widths = await frame.evaluate(async () => {
    const texts = [{ text: '한국어 보드 회의', size: 16, weight: 400 }]
    const { results } = JSON.parse(await window.kitBoard.textMetrics(JSON.stringify({ texts })))
    const ns = 'http://www.w3.org/2000/svg'
    const svg = document.body.appendChild(document.createElementNS(ns, 'svg'))
    const text = svg.appendChild(document.createElementNS(ns, 'text'))
    text.setAttribute('font-family', "'Inter', 'Droid Sans Fallback', 'NanumGothic', sans-serif")
    text.setAttribute('font-size', '16')
    text.setAttribute('style', 'font-kerning:none;font-variant-ligatures:none;font-optical-sizing:none;white-space:pre')
    text.textContent = texts[0].text
    const browser = text.getComputedTextLength()
    svg.remove()
    return { engine: results[0].width, browser }
  })
  step('the engine lays Korean out at the width the browser draws it', Math.abs(widths.engine - widths.browser) < 0.5, JSON.stringify(widths))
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

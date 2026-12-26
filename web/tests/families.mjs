// Serif and monospace text in a real browser, through the development host: node tests/families.mjs [chromium|webkit]
// Each has a face of its own, Lora and JetBrains Mono, which the engine asks for once a text is set in it: a
// board without one never loads it, and the browser draws the text as wide as the engine laid it out. Needs
// the engine and fonts built into public/ (pnpm run engine). Run it with no HTTP proxy set.
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { hostRun, pageIdentities } from './agent-ids.mjs'
import { readFileSync } from 'node:fs'

const which = process.argv[2] ?? 'chromium'
const lock = JSON.parse(readFileSync(new URL('../../resources.lock.json', import.meta.url), 'utf8')).files
const FACES = { serif: ['Lora', '/Lora-Variable.ttf'], mono: ['JetBrains Mono', '/JetBrainsMono-Variable.ttf'] }
const files = Object.entries(FACES).map(([family, [, name]]) => ({ family, url: `/resources/fonts/${lock.find((file) => file.path.endsWith(name)).sha256}.ttf` }))
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
// Without hinting, headless Chromium on Linux gives the fonts' own advances, as on macOS.
const browser = await (which === 'webkit' ? webkit.launch() : chromium.launch({ args: process.platform === 'linux' ? ['--font-render-hinting=none'] : [] }))
const page = await (await browser.newContext({ viewport: { width: 1280, height: 900 } })).newPage()
const errors = []
const served = new Set()
let failures = 0
page.on('pageerror', (error) => errors.push(error.message))
page.context().on('response', (response) => {
  const file = files.find(({ url }) => response.url().endsWith(url))
  if (file && (response.status() === 200 || response.status() === 304)) served.add(file.family)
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
  step('a board without serif and monospace text does not load their fonts', served.size === 0, [...served].join(' '))

  const [shown] = await pageIdentities(page)
  const words = 'Report 12: office -> first'
  let y = 360
  for (const [family, [name]] of Object.entries(FACES)) {
    y += 50
    const added = await hostRun(page, [
      { command: 'element.add', params: { page: shown, elements: [{ kind: 'text', frame: { x: 0, y }, text: words, fontFamily: family, fontSize: 24 }] } },
    ])
    const id = added.completed[0].result.ids[0]
    const read = () =>
      frame.evaluate((id) => {
        const text = document.querySelector(`[data-testid="board-svg"] [data-id="${id}"] text`)
        return text ? { css: text.getAttribute('font-family'), browser: text.getComputedTextLength() } : null
      }, id)
    step(`${family} text names ${name} first`, await until(async () => (await read())?.css.startsWith(`'${name}'`)), (await read())?.css ?? 'not drawn')
    step(`the page loads ${name}`, await until(async () => served.has(family)))
    step(
      `the page draws with ${name}`,
      await until(() => frame.evaluate((name) => [...document.fonts].some((face) => face.family.replaceAll('"', '') === name && face.status === 'loaded'), name)),
    )
    const engine = await frame.evaluate(
      async ([text, family]) => JSON.parse(await window.kitBoard.textMetrics(JSON.stringify({ texts: [{ text, size: 24, family }] }))).results[0].width,
      [words, family],
    )
    step(`${family} text is as wide as the engine laid it out`, await until(async () => Math.abs((await read()).browser - engine) < 0.5), JSON.stringify({ engine, ...(await read()) }))
  }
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

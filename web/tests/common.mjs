// KitCommon 1.0's shared editor test on the board's sample, through the development host:
// node tests/common.mjs [chromium|webkit]. kition-base's `checkCommonEditor`
// (`@kition/base/dev-host/common-smoke`) checks what the editor frame draws for every kit: the status
// bar, the export button and Mod+Shift+E opening the export dialog with the manifest's formats and
// Cancel before Export, the File menu's rows in their order, the command palette and the zoom
// control. The shared checks wait for the frame to be ready. Board also checks that its canvas
// opens and records any page errors. Run it with no HTTP proxy set: the dev server is on loopback.
import { readFileSync } from 'node:fs'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { checkCommonEditor } from '@kition/base/dev-host/common-smoke'

const manifest = JSON.parse(readFileSync(new URL('../../kit.json', import.meta.url), 'utf8'))
const which = process.argv[2] === 'webkit' ? 'webkit' : 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
let failures = 0
try {
  const page = await (await browser.newContext({ viewport: { width: 1280, height: 900 } })).newPage()
  const errors = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.goto(`${origin}/dev.html?modes=menus&locale=en-US`)
  const kit = await (await page.waitForSelector('#kit')).contentFrame()
  // The board is open, and its commands are in: the canvas is drawn and File ▸ Export ▸ exists.
  await kit.getByTestId('board-canvas').waitFor({ state: 'visible', timeout: 30000 })
  await kit.locator('.kui-frame-top [data-kit-ui-id="menu:File"]').first().click()
  await kit.locator('.kui-popover [data-kit-ui-id="menu:File/Export"]').first().waitFor({ state: 'visible', timeout: 30000 })
  await kit.locator('.kui-app').first().press('Escape')
  const results = await checkCommonEditor(kit, { exports: manifest.exports.length, zoom: true })
  for (const result of results) {
    if (!result.ok) failures += 1
    console.log(`${result.ok ? 'PASS' : 'FAIL'} ${manifest.id} ${result.step} - ${result.detail}`)
  }
  if (errors.length) failures += 1
  console.log(`${errors.length ? 'FAIL' : 'PASS'} no page errors${errors.length ? ` - ${errors.join(' | ')}` : ''}`)
} finally {
  await browser.close()
  await server.close()
}
console.log(`${which}: ${failures ? `${failures} failed` : 'all passed'}`)
process.exit(failures ? 1 : 0)

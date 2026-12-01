// KitCommon 1.0's shared editor test on the board's sample, through the development host:
// node tests/common.mjs [chromium|webkit]. kition-sdk's common smoke (`@kition/sdk/dev-host/common-smoke`)
// checks what the editor frame draws for every kit: the status bar, the export button and Mod+Shift+E
// opening the export dialog with the manifest's formats and Cancel before Export, the File menu's rows
// in their order, the command palette and the zoom control. It prints PASS or FAIL per step.
// Run it with no HTTP proxy set: the dev server is on loopback.
import { readFileSync } from 'node:fs'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { runCommonSmoke } from '@kition/sdk/dev-host/common-smoke'

const manifest = JSON.parse(readFileSync(new URL('../../kit.json', import.meta.url), 'utf8'))
await runCommonSmoke({
  kit: manifest.id,
  config: new URL('../vite.config.ts', import.meta.url).pathname,
  browser: process.argv[2] === 'webkit' ? webkit : chromium,
  createServer,
  expect: { exports: manifest.exports.length, zoom: true },
})

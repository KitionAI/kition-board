// The board editor in each display mode (kit-editor's EditorFrame: Menus and Classic), through the
// development host: node tests/modes.mjs [chromium|webkit]
// kition-sdk's mode smoke (`@kition/sdk/dev-host/mode-smoke`). Run it with no HTTP proxy set.
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { runModeSmoke } from '@kition/sdk/dev-host/mode-smoke'

await runModeSmoke({ kit: 'kit.board', config: new URL('../vite.config.ts', import.meta.url).pathname, browser: process.argv[2] === 'webkit' ? webkit : chromium, createServer })

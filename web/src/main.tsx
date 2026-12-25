import { createRoot } from 'react-dom/client'
import { connectHost, createKitStrings, defineKitUi } from '@kition/sdk/editor'
import '@kition/sdk/editor/styles.css'
import './app.css'
import { App } from './App'
import './commandIcons'
import { boardMenus } from './menus'
import { CATALOGS, phrasesFor } from './strings'
import { TOOLS } from './tools'
import manifest from '../../kit.json'

/** Every element this editor draws besides engine commands: its menus and their own rows, the rail, the panel (Kit UI protocol section 9). */
const KIT_UI = defineKitUi({
  menus: boardMenus(createKitStrings(CATALOGS, 'en-US')),
  tools: [
    ...TOOLS.map((tool) => ({ id: `tool:${tool.id}`, label: CATALOGS['en-US'][tool.label] ?? tool.label })),
  ],
  panels: [
    { id: 'panel:style', label: 'Style' },
    { id: 'panel:shapes', label: 'Shapes' },
  ],
  tabs: [],
  groups: [],
  controls: [],
})

/**
 * The faces the engine measures with (`engine.ts`), for the browser: the fragments name these
 * families, so the browser draws the advances the engine laid out. Loaded from the package's own
 * folder, wherever a host serves it: Inter now, the others when text on the page names them (the
 * engine was given the file for a board with such text, or a person is typing some).
 */
function loadFonts() {
  const url = (file: string) => `url(${new URL(`./resources/fonts/${file}`, document.baseURI).href})`
  const inter = new FontFace('Inter', url('Inter-Variable.ttf'), { weight: '100 900' })
  document.fonts.add(inter)
  void inter.load().catch(() => undefined)
  document.fonts.add(new FontFace('Droid Sans Fallback', url('DroidSansFallbackFull.ttf')))
  document.fonts.add(new FontFace('NanumGothic', url('NanumGothic-Regular.ttf')))
}

loadFonts()
const root = createRoot(document.getElementById('root')!)

// Opened outside a host, the page says where it belongs instead of waiting forever.
const alone = window.setTimeout(() => {
  const t = createKitStrings(CATALOGS, navigator.language)
  root.render(<div className="kui-alone">{t('noHost')}</div>)
}, 3000)

// The editor opens in Menus, a whiteboard's display mode (`ui.display`). The manifest's `exports`
// give the frame its export button and dialog (KitCommon CM-F); the engine answers the file's bytes
// in `agent.export.data`.
void connectHost({
  id: manifest.id,
  version: manifest.version,
  capabilities: ['ai', 'kdm-state', 'lease', 'presence', 'history-authors'],
  ui: KIT_UI,
  display: manifest.ui.display,
  exports: manifest.exports,
  exportData: manifest.agent.export.data,
  // Its `editorOnly` closes the person's commands and parameters to an agent's `ai/run` too.
  agent: manifest.agent,
}).then((host) => {
  window.clearTimeout(alone)
  // No StrictMode: its doubled effects would open the document twice, in two engine workers.
  root.render(<App host={host} phrase={phrasesFor(host.init.locale)} />)
})

// The board's clipboard without a browser: node tests/clipboard.mjs. A paste places what the system
// clipboard carries: words copied elsewhere after a copy here are not that copy, which is only for
// a clipboard that cannot be read or that the copy never reached. A file card names its file
// relative to its board's folder, so one pasted into a board of another folder names the same file
// from there (web/src/board/clipboard.ts, web/src/board/paths.ts).
import { copy, carried, payloadFor, systemText, withoutBoard } from '../src/board/clipboard.ts'
import { relativePath, rootedPath } from '../src/board/paths.ts'

let failures = 0
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}${detail ? ` - ${detail}` : ''}`)
}

// The browser's clipboard: `text` is what it carries; `writes` and `reads`: what the page may do.
const system = { text: '', writes: true, reads: true }
const refuse = () => Promise.reject(new Error('not allowed'))
globalThis.window = { setTimeout }
Object.defineProperty(globalThis, 'navigator', {
  configurable: true,
  value: {
    clipboard: {
      writeText: (text) => (system.writes ? Promise.resolve().then(() => void (system.text = text)) : refuse()),
      readText: () => (system.reads ? Promise.resolve(system.text) : refuse()),
    },
  },
})
/** A paste event's data: text, or something that has none (a page's formatting, a file). */
const event = (text = system.text) => ({ types: [text ? 'text/plain' : 'text/html'], files: [], items: [], getData: () => text })
const unreadable = {
  get files() {
    throw new Error('not allowed')
  },
}

const MIME = 'application/x-kition-board+json'
const shape = (id) => ({ id, kind: 'shape' })
const engine = (...elements) => async () => ({ mime: MIME, version: 1, elements })
const ids = (payload) => payload?.elements.map((element) => element.id).join() ?? null
const BOARD = 'Plans/Launch.kboard'

// 1. What the clipboard carries.
await copy(engine(shape('a')), ['a'], BOARD)
step('a copy pastes', ids(await payloadFor(carried(event()), BOARD)) === 'a')
step('a copy pastes from a menu', ids(await payloadFor(await systemText(), BOARD)) === 'a')
system.text = 'words from another application'
step('words copied later are not the older copy', (await payloadFor(carried(event()), BOARD)) === null)
step('nor from a menu', (await payloadFor(await systemText(), BOARD)) === null)
system.text = ''
step('nor is something with no text copied later', (await payloadFor(carried(event()), BOARD)) === null)
step('where the event cannot be read, the copy kept here pastes', ids(await payloadFor(carried(unreadable), BOARD)) === 'a')
step('where the browser gave the event nothing, too', ids(await payloadFor(carried({ ...event(''), types: [] }), BOARD)) === 'a')
step('with no event either', ids(await payloadFor(null, BOARD)) === 'a')
system.reads = false
step('nor the clipboard from a menu', ids(await payloadFor(await systemText(), BOARD)) === 'a')
system.reads = true

// 2. A copy the system clipboard refused: what it carries is older than the copy.
system.text = 'older words'
system.writes = false
await copy(engine(shape('b')), ['b'], BOARD)
step('a copy the clipboard refused pastes over older words', ids(await payloadFor(carried(event()), BOARD)) === 'b')
system.writes = true

// 3. A paste pressed while the copy runs saw what the clipboard carried before it.
const running = copy(engine(shape('c')), ['c'], BOARD)
const early = carried(event('older words'))
step('a paste pressed while the copy runs places that copy', ids(await payloadFor(early, BOARD)) === 'c')
await running

// 4. A copy without a payload answers so and leaves the one before it.
step('a refused copy answers false', (await copy(async () => null, ['x'], BOARD)) === false)
step('and the copy before it stays', ids(await payloadFor(carried(event()), BOARD)) === 'c')

// 5. A file card between folders.
const card = (path) => ({ id: 'k', kind: 'card', card: { target: { path, fileId: 'f1' }, caption: 'Plan' } })
const target = (payload) => payload?.elements[0].card.target
const between = async (path, to) => {
  await copy(engine(card(path)), ['k'], 'Plans/Launch.kboard')
  return target(await payloadFor(carried(event()), to))
}
step('a card pasted into the same folder names its file as before', (await between('notes/Plan.md', 'Plans/Other.kboard')).path === 'notes/Plan.md')
step('into the folder above it', (await between('notes/Plan.md', 'Overview.kboard')).path === 'Plans/notes/Plan.md')
step('into another folder', (await between('../Shared/Plan.md', 'Reviews/2026/Q4.kboard')).path === '../../Shared/Plan.md')
step('the file id stays', (await between('Plan.md', 'Overview.kboard')).fileId === 'f1')
step('a target above the workspace stays as it is', (await between('../../Plan.md', 'Overview.kboard')).path === '../../Plan.md')
const link = { id: 'l', kind: 'card', card: { target: { url: 'https://example.com/a' } } }
await copy(engine(link), ['l'], BOARD)
step('a link card stays as it is', JSON.stringify(target(await payloadFor(carried(event()), 'Overview.kboard'))) === '{"url":"https://example.com/a"}')

step("one named from the workspace's root stays so, on the same board", (await between('/Shared/Plan.md', 'Plans/Launch.kboard')).path === '/Shared/Plan.md')
step('and in another folder', (await between('/Shared/Plan.md', 'Reviews/Q4.kboard')).path === '/Shared/Plan.md')
const boardCard = (path, kind = 'board') => ({ id: 'b', kind: 'card', card: { kind, target: { path } } })
await copy(engine(boardCard('Plans/Launch.kboard'), shape('s')), ['b', 's'], 'Index.kboard')
const landed = await payloadFor(carried(event()), BOARD)
step('a card of a board pasted into that board is left out', ids(withoutBoard(landed, BOARD)) === 's', JSON.stringify(landed))
step('and stays on any other', ids(withoutBoard(await payloadFor(carried(event()), 'Plans/Other.kboard'), 'Plans/Other.kboard')) === 'b,s')
step('a file card of that name stays', ids(withoutBoard({ elements: [boardCard('Launch.kboard', 'file')] }, BOARD)) === 'b')

// 6. The two ways a path is written.
step('a workspace path from a leading slash', rootedPath('/Plans/Launch.kboard', './a/../Plan.md') === '/Plans/Plan.md')
step('a rooted path stays', rootedPath(BOARD, '/Plan.md') === '/Plan.md')
step('and reads back', relativePath(BOARD, rootedPath(BOARD, '../a/b.md')) === '../a/b.md')

console.log(failures ? `${failures} failed` : 'all passed')
process.exit(failures ? 1 : 0)

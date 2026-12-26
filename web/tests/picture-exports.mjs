// The pictures of an export, without a browser: node tests/picture-exports.mjs. The engine draws a
// picture only with bytes it was given, so an export, a print and an agent's look wait until it was
// handed those of the pictures they draw, for a while, and the person is told of the ones that did not come
// (web/src/board/pictures.ts `drawnWithPictures`).
import { createHash } from 'node:crypto'
import { PictureResolver, drawnWithPictures } from '../src/board/pictures.ts'
import { CATALOGS } from '../src/strings.ts'

let failures = 0
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}${detail ? ` - ${detail}` : ''}`)
}
const picture = (text) => {
  const bytes = new TextEncoder().encode(text)
  return { bytes, ref: `kition-asset:${createHash('sha256').update(bytes).digest('hex')}` }
}
const [logo, plan] = [picture('logo'), picture('plan')]

/**
 * An open board showing both pictures, the logo on the page `first`, over a host that has `kept` and
 * answers slowly (`waits` milliseconds, never with Infinity).
 */
function open(kept, { waits = 5, wait } = {}) {
  const held = new Set()
  const log = []
  const pages = ['first', 'second']
  const reads = []
  const store = {
    keeps: () => true,
    get: async (ref) => {
      reads.push(ref)
      await new Promise((resolve) => waits === Infinity || setTimeout(resolve, waits))
      const found = kept.find((item) => item.ref === ref)
      return found ? { bytes: found.bytes.slice().buffer, mime: 'image/png' } : null
    },
  }
  const pictures = new PictureResolver(store, {
    wanted: async () => [logo, plan].map((item) => item.ref).filter((ref) => !held.has(ref)),
    give: async (ref) => !held.has(ref) && Boolean(held.add(ref)),
  })
  const drawing = {
    drawnBy: async (command, params) => {
      if (params.format === 'none') throw new Error('invalid-params')
      const page = params.pages ? pages[Number(params.pages) - 1] : null
      const shown = page ? [page === 'first' ? logo : plan] : [logo, plan]
      return { pages: page && [page], pictures: shown.map((item) => item.ref).filter((ref) => !held.has(ref)) }
    },
    pageRange: async (ids) => ids.map((id) => pages.indexOf(id) + 1).join(','),
    hand: (refs) => pictures.hand(refs, wait),
  }
  const execute = async (command, params, origin) => {
    log.push([command, held.size, params, origin])
    return JSON.stringify(held.size < 2 && command.startsWith('file.') ? { base64: '', note: `${2 - held.size} drawn as an empty box` } : { base64: '' })
  }
  const told = []
  return { log, told, pages, reads, pictures, execute: drawnWithPictures(execute, drawing, (note) => told.push(note)) }
}

for (const command of ['file.export', 'file.print', 'file.render']) {
  const board = open([logo, plan])
  const params = { format: 'pdf' }
  const answer = await board.execute(command, params)
  step(`${command} draws with every picture's bytes`, board.log.length === 1 && board.log[0][1] === 2 && board.log[0][2] === params, JSON.stringify(board.log))
  step(`${command} says nothing when all are there`, board.told.length === 0 && JSON.parse(answer).note === undefined)
}
{
  const board = open([logo])
  const answer = await board.execute('file.export', { format: 'png' })
  step('the person is told of a picture that did not come', board.told.join() === '1 drawn as an empty box' && JSON.parse(answer).note === board.told[0], board.told.join())
  const agent = { kind: 'agent', principal: 'a' }
  await board.execute('file.export', { format: 'png' }, agent)
  step("an agent reads it in the answer; the person's screen stays quiet", board.told.length === 1 && board.log.at(-1)[3] === agent)
}
{
  const board = open([logo, plan])
  await board.execute('element.add', {})
  step('any other command runs at once', board.log[0][1] === 0)
}
{
  const board = open([logo, plan])
  const running = board.execute('file.export', { format: 'png', pages: '1' })
  board.pages.reverse()
  await running
  step('an export waits for the pictures of its page alone', board.reads.join() === logo.ref, board.reads.join())
  step('and writes that page, wherever it stands by then', board.log[0][2].pages === '2' && board.log[0][2].format === 'png', JSON.stringify(board.log[0][2]))
}
{
  // A host that never answers, while the board changes and asks for its pictures again and again.
  const board = open([logo, plan], { waits: Infinity, wait: 50 })
  void board.pictures.feedEngine()
  const busy = setInterval(() => void board.pictures.feedEngine(), 5)
  await board.execute('file.print', {})
  clearInterval(busy)
  step('a drawing goes on without the pictures that do not come', board.log.length === 1 && board.told.length === 1, board.told.join())
}
{
  const board = open([logo, plan])
  await board.execute('file.export', { format: 'none' })
  step('parameters the engine cannot take are its own to refuse', board.log.length === 1 && board.log[0][2].format === 'none')
}
for (const [locale, words] of Object.entries(CATALOGS)) step(`the notice is worded in ${locale}`, Boolean(words.picturesLeftOut) && ['copyFailed', 'cutTooMany', 'cutTooManyHint', 'pasteOwnCard', 'labelChanged'].every((key) => Boolean(words[key])))

console.log(failures ? `${failures} failed` : 'all passed')
process.exit(failures ? 1 : 0)

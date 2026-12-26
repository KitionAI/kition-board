// The pictures of an export, without a browser: node tests/picture-exports.mjs. The engine draws a
// picture only with bytes it was given, so an export, a print and an agent's look wait until it was
// handed those of the board's pictures, and the person is told of the ones that did not come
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

/** An open board showing both pictures, over a host that has `kept` and answers slowly. */
function open(kept) {
  const held = new Set()
  const log = []
  const store = {
    keeps: () => true,
    get: async (ref) => {
      await new Promise((resolve) => setTimeout(resolve, 5))
      const found = kept.find((item) => item.ref === ref)
      return found ? { bytes: found.bytes.slice().buffer, mime: 'image/png' } : null
    },
  }
  const pictures = new PictureResolver(store, {
    wanted: async () => [logo, plan].map((item) => item.ref).filter((ref) => !held.has(ref)),
    give: async (ref) => !held.has(ref) && Boolean(held.add(ref)),
  })
  const execute = async (command, params, origin) => {
    log.push([command, held.size, params, origin])
    return JSON.stringify(held.size < 2 && command.startsWith('file.') ? { base64: '', note: `${2 - held.size} drawn as an empty box` } : { base64: '' })
  }
  const told = []
  return { log, told, execute: drawnWithPictures(execute, () => pictures.feedEngine(), (note) => told.push(note)) }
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
for (const [locale, words] of Object.entries(CATALOGS)) step(`the notice is worded in ${locale}`, Boolean(words.picturesLeftOut) && Boolean(words.copyFailed) && Boolean(words.copyFailedHint))

console.log(failures ? `${failures} failed` : 'all passed')
process.exit(failures ? 1 : 0)

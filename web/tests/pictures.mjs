// The board's pictures and the host's asset store, without a browser: node tests/pictures.mjs.
// A picture is kept in the host's store (asset.put) and the board stores its reference
// (`kition-asset:<sha256>` with its type, size, name and pixel size), never its bytes; a host that
// keeps no assets refuses the picture with the person's notice and nothing is stored anywhere; the
// one resolver gives the canvas the asset's address and hands the engine the bytes of the pictures
// it lacks, read from the host's store, each once (web/src/board/pictures.ts). The browser half is
// web/tests/editing.mjs (case board.editing/pictures).
import { createHash } from 'node:crypto'
import { MAX_PICTURE_BYTES, PictureResolver, PicturesUnavailable, keepPicture, keepsPictures } from '../src/board/pictures.ts'
import { CATALOGS } from '../src/strings.ts'

let failures = 0
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}${detail ? ` - ${detail}` : ''}`)
}

const PNG = Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAEUlEQVR4nGMIc73yH4QZYAwAUnYJuZK5ts8AAAAASUVORK5CYII='), (c) => c.charCodeAt(0))
const HASH = createHash('sha256').update(PNG).digest('hex')
const REF = `kition-asset:${HASH}`

/** A host's asset store as the SDK's putAsset/getAsset/assetUrl/hostKeepsAssets see it; `keeps: false` is a host without asset.put and asset.get. */
function fakeStore({ keeps = true } = {}) {
  const kept = new Map()
  const calls = []
  return {
    kept,
    calls,
    store: {
      keeps: () => keeps,
      put: async (bytes, mime, name) => {
        calls.push(['put', mime, name])
        if (!keeps) return null
        const hash = createHash('sha256').update(bytes).digest('hex')
        if (!kept.has(hash)) kept.set(hash, { bytes: bytes.slice(), mime })
        return `kition-asset:${hash}`
      },
      get: async (ref) => {
        calls.push(['get', ref])
        const found = keeps ? kept.get(ref.slice('kition-asset:'.length)) : null
        return found ? { bytes: found.bytes.slice().buffer, mime: found.mime } : null
      },
      url: async (ref) => {
        calls.push(['url', ref])
        return keeps && kept.has(ref.slice('kition-asset:'.length)) ? `blob:asset/${ref}` : null
      },
    },
  }
}

/** The engine's side: the references it shows, the bytes it was given. */
function fakeEngine(shown) {
  const given = new Map()
  return {
    given,
    engine: {
      wanted: async () => shown.filter((ref) => !given.has(ref)),
      give: async (ref, bytes) => {
        if (createHash('sha256').update(bytes).digest('hex') !== ref.slice('kition-asset:'.length)) throw new Error('invalid-params: the bytes do not hash')
        if (given.has(ref)) return false
        given.set(ref, bytes)
        return true
      },
    },
  }
}

// 1. Insert: the bytes go to the host's store, the board gets the reference and its properties.
{
  const { store, kept } = fakeStore()
  const image = await keepPicture(store, { bytes: PNG, mime: 'image/png', name: ' dot.png ', pixels: { w: 2, h: 2 } }, 'no store')
  step('a picture is kept in the host\'s asset store', kept.has(HASH) && kept.get(HASH).bytes.length === PNG.length, [...kept.keys()].join())
  step(
    'and the board gets its reference with its type, size, name and pixel size, no bytes',
    JSON.stringify(image) === JSON.stringify({ asset: REF, mime: 'image/png', size: PNG.length, name: 'dot.png', pixelWidth: 2, pixelHeight: 2 }),
    JSON.stringify(image),
  )
  const unnamed = await keepPicture(store, { bytes: PNG, mime: 'image/png', pixels: null }, 'no store')
  step('the same bytes are kept once; a picture without name or pixel size has neither', kept.size === 1 && JSON.stringify(unnamed) === JSON.stringify({ asset: REF, mime: 'image/png', size: PNG.length }), JSON.stringify(unnamed))
  const empty = await keepPicture(store, { bytes: new Uint8Array(), mime: 'image/png', pixels: null }, 'no store').catch((error) => error)
  step('an empty picture is refused', empty instanceof Error && !(empty instanceof PicturesUnavailable))
  const huge = { byteLength: MAX_PICTURE_BYTES + 1 }
  const tooLarge = await keepPicture(store, { bytes: huge, mime: 'image/png', pixels: null }, 'no store').catch((error) => error)
  step('a picture over 64 MiB is refused before it reaches the host', tooLarge instanceof Error && /larger than/.test(tooLarge.message) && kept.size === 1)
}

// 2. A host without asset services: refused with the person's notice, nothing kept or sent.
{
  const { store, calls } = fakeStore({ keeps: false })
  const notice = CATALOGS['en-US'].picturesUnavailable
  const refused = await keepPicture(store, { bytes: PNG, mime: 'image/png', name: 'dot.png', pixels: null }, notice).catch((error) => error)
  step('without the host\'s asset store a picture is refused with the notice', refused instanceof PicturesUnavailable && refused.message === notice, String(refused))
  step('and nothing is sent to the host', calls.length === 0, JSON.stringify(calls))
  step('keepsPictures says so', !keepsPictures(store) && !keepsPictures(null) && keepsPictures(fakeStore().store))
  const noHost = await keepPicture(null, { bytes: PNG, mime: 'image/png', pixels: null }, notice).catch((error) => error)
  step('a page without a host refuses it the same way', noHost instanceof PicturesUnavailable)
  // A host that announces the services but keeps nothing: refused too, never a picture without bytes.
  const liar = { ...fakeStore().store, put: async () => null }
  const unkept = await keepPicture(liar, { bytes: PNG, mime: 'image/png', pixels: null }, notice).catch((error) => error)
  step('a host that answers no reference refuses it', unkept instanceof PicturesUnavailable)
  for (const locale of ['en-US', 'zh-CN']) {
    const catalog = CATALOGS[locale]
    step(`the notice is in ${locale}`, typeof catalog.picturesUnavailable === 'string' && typeof catalog.picturesUnavailableHint === 'string' && catalog.picturesUnavailable !== catalog.picturesUnavailableHint)
  }
  step('the two locales say it differently', CATALOGS['zh-CN'].picturesUnavailable !== CATALOGS['en-US'].picturesUnavailable)
}

// 3. Show: one resolver for the canvas's addresses and the engine's bytes.
{
  const { store, calls } = fakeStore()
  await keepPicture(store, { bytes: PNG, mime: 'image/png', pixels: null }, 'no store')
  const other = `kition-asset:${'0'.repeat(64)}`
  const { engine, given } = fakeEngine([REF, other])
  const pictures = new PictureResolver(store, engine)
  step('the canvas gets the asset\'s address from the host', (await pictures.url(REF)) === `blob:asset/${REF}`)
  calls.length = 0
  await pictures.url(REF)
  step('asked for once', calls.length === 0, JSON.stringify(calls))
  step('a picture the host does not have resolves to nothing (the placeholder stays)', (await pictures.url(other)) === null)
  step('a path or a web address is no reference', (await pictures.url('pictures/dot.png')) === null && (await pictures.url('https://example.com/dot.png')) === null)
  const took = await pictures.feedEngine()
  step('the engine gets the bytes of the pictures it shows from the host', took && given.size === 1 && given.get(REF)?.length === PNG.length, [...given.keys()].join())
  calls.length = 0
  step('fed again, it takes nothing new; the missing one is asked for again', !(await pictures.feedEngine()) && calls.some(([kind, ref]) => kind === 'get' && ref === other) && !calls.some(([kind, ref]) => kind === 'get' && ref === REF), JSON.stringify(calls))
  const giving = new PictureResolver(store, fakeEngine([REF]).engine)
  step('a picture just inserted is handed over without reading the host', await giving.give(REF, PNG))
  const viewer = new PictureResolver(fakeStore({ keeps: false }).store, fakeEngine([REF]).engine)
  step('without the host\'s asset store nothing resolves and the engine gets nothing', (await viewer.url(REF)) === null && !(await viewer.feedEngine()))
}

console.log(failures ? `${failures} failed` : 'all passed')
process.exit(failures ? 1 : 0)

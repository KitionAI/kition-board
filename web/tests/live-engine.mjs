import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import test from 'node:test'
import init, { BoardDocument } from '../public/engine/kition_board_kit.js'

await init({ module_or_path: await readFile(new URL('../public/engine/kition_board_kit_bg.wasm', import.meta.url)) })
const name = 'Together.kboard'
const run = (doc, command, params) => JSON.parse(doc.execute(command, JSON.stringify(params)))
const shape = x => ({ kind: 'shape', position: { x, y: 50 }, size: { w: 80, h: 50 }, text: '🪁' })
const copy = (doc, id) => run(doc, 'edit.copy', { ids: [id] }).elements[0]
const label = (doc, id, text) => run(doc, 'element.setText', { id, text })
const same = (a, b, message) => assert(Buffer.from(a).equals(Buffer.from(b)), message)

function room(t) {
  let seq = 0n
  const first = BoardDocument.create(name, 800, 600)
  const ids = run(first, 'element.add', { elements: [shape(50), shape(220), shape(400)] }).created
  const docs = []
  const track = doc => {
    docs.push(doc)
    t.after(() => doc.free())
    doc.startLive(seq)
    return doc
  }
  track(first)
  const join = () => {
    const version = first.version()
    const file = first.save(name)
    const snapshot = first.snapshot()
    const doc = BoardDocument.openWithReplica(name, file, snapshot, first.blobs())
    same(doc.version(), version, 'a matching checkpoint keeps its version')
    same(doc.snapshot(), snapshot, 'cold open keeps the snapshot bytes')
    same(doc.save(name), file, 'cold save keeps the file bytes')
    assert.deepEqual(JSON.parse(new TextDecoder().decode(doc.exportChanges(version))).changes, [])
    track(doc)
    assert.equal(doc.exportLive().length, 0, 'no import on checkpoint open')
    return doc
  }
  const peer = join()
  const submit = doc => {
    const changes = doc.exportLive()
    assert(changes.length > 0, 'edit has pending bytes')
    ++seq
    for (const other of docs.filter(other => other !== doc)) {
      other.addBlobs(doc.blobs())
      other.receiveLive(seq, changes)
    }
    doc.acceptLive(seq, changes)
  }
  const agree = () => {
    for (const doc of docs) {
      same(doc.snapshot(), first.snapshot(), 'all snapshot bytes agree')
      same(doc.version(), first.version(), 'all version bytes agree')
      assert.equal(doc.exportLive().length, 0)
    }
  }
  return { first, peer, ids, docs, join, submit, agree }
}

test('Board declares its ordered editor and object leases', async () => {
  const manifest = JSON.parse(await readFile(new URL('../../kit.json', import.meta.url)))
  assert(manifest.capabilities.includes('live-editing'), 'Board advertises live-editing')
  assert(manifest.collaboration.leases.includes('object'))
  assert(manifest.collaboration.leases.includes('page'))
  assert.equal(manifest.collaboration.merge, undefined)
})

test('two people edit separate shapes and the same text, then undo only their own submission', t => {
  const { first, peer, ids: [a, b, c], submit, agree, join } = room(t)
  run(first, 'element.move', { ids: [a, b], delta: [10, 20] })
  label(peer, c, 'peer')
  const before = peer.version()
  const touched = JSON.parse(peer.touchedObjects([first.exportLive()]))[0]
  assert(touched.includes(a) && touched.includes(b))
  same(peer.version(), before)
  submit(first)
  submit(peer)
  for (const doc of [first, peer]) {
    assert.equal(copy(doc, b).position.x, 230)
    assert.equal(copy(doc, c).text, 'peer')
  }
  first.undo()
  submit(first)
  assert.equal(copy(peer, a).position.x, 50)
  assert.equal(copy(peer, b).position.x, 220)
  assert.equal(copy(peer, c).text, 'peer')
  label(first, a, '🪁A')
  label(peer, a, '🪁B')
  submit(first)
  submit(peer)
  assert.equal(copy(first, a).text, '🪁AB')
  first.undo()
  submit(first)
  assert.equal(copy(peer, a).text, '🪁B')
  const late = join()
  label(late, a, '🪁B!')
  submit(late)
  assert.equal(copy(peer, a).text, '🪁B!')
  agree()
})

test('ordered deletion removes a pending write and a reorder preserves a peer edit', t => {
  const { first, peer, ids: [a, b], submit, agree } = room(t)
  run(first, 'element.reorder', { ids: [a], placement: 'front' })
  label(peer, b, 'pending')
  submit(first)
  submit(peer)
  assert.equal(copy(first, b).text, 'pending')
  run(first, 'element.delete', { ids: [a] })
  label(peer, a, 'superseded')
  submit(first)
  assert.equal(peer.exportLive().length, 0, 'deleted text has no surviving write')
  agree()
})

test('three writers converge through seeded overlapping text, moves, creates and deletes', t => {
  const { ids, docs, join, submit, agree } = room(t)
  join()
  let seed = 7741
  const next = n => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0
    return Math.floor(seed / 4294967296 * n)
  }
  for (let round = 0; round < 24; round++) {
    for (const doc of docs) {
      const id = ids[next(ids.length)]
      switch (next(4)) {
        case 0: label(doc, id, copy(doc, id).text + String.fromCharCode(65 + next(26))); break
        case 1: run(doc, 'element.move', { ids: [id], delta: [next(7) + 1, next(7)] }); break
        case 2: {
          const added = run(doc, 'element.add', { elements: [shape(next(600))] }).created
          if (round % 2) run(doc, 'element.delete', { ids: added })
          break
        }
        default: run(doc, 'element.rotate', { ids: [id], degrees: next(20) + 1 })
      }
    }
    const start = next(3)
    for (let i = 0; i < 3; i++) {
      const doc = docs[(i + start) % 3]
      if (doc.exportLive().length) submit(doc)
    }
    agree()
  }
  join()
  agree()
})

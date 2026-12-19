import assert from 'node:assert/strict'
import { mkdir } from 'node:fs/promises'
import { agentSteps, identities, pageIdentities } from './agent-ids.mjs'
import { open } from './hand/harness.mjs'

const h = await open(process.argv[2], 'modes=classic&locale=en-US&kdm-state=1&live=1&leases=1&presence=1')
const { page, kit, board, until } = h
const ada = { principal: 'peer-ada', name: 'Ada', color: '#bd4776' }
const shape = x => ({ kind: 'shape', text: 'Team', frame: { x, y: 200, width: 150, height: 80 } })
const scopes = (page, id) => JSON.stringify({ type: 'object', page, id })
const held = scope => ({ scope, holder: { principalId: ada.principal, name: ada.name, color: ada.color, self: false } })
const setPeers = (peers, leases) => page.evaluate(([peers, leases]) => window.devHost.setPeers(peers, leases), [peers, leases])
// Agent lease refusals are RPC errors. Keep the number of completed writes observable
// alongside the version check, and verify the host carried the holder on the refusal.
const guardedAgent = async steps => identities(await page.evaluate(async steps => {
  try { return await window.devHost.connection().ai.run(steps, false) }
  catch (err) {
    if (err.data?.reason !== 'held' || err.data.holder?.name !== 'Ada' || err.data.holder?.color !== '#bd4776') throw err
    return { completed: steps.slice(0, err.data.step) }
  }
}, agentSteps(steps, await pageIdentities(page))))
const version = () => page.evaluate(async () => Array.from(new Uint8Array(await window.devHost.connection().kdmState.version())))
// The outputs, read by the host (`origin: 'system'`): file.print is the editor's own command, closed to agents.
const outputs = () => page.evaluate(async () => {
  const { ai } = window.devHost.connection()
  const results = [(await ai.preview(96)).png]
  for (const [command, params] of [['file.export', { format: 'png' }], ['file.export', { format: 'svg' }], ['file.export', { format: 'pdf' }], ['file.print', {}]]) {
    const result = (await ai.run([{ command, params }], false, { origin: 'system' })).completed[0].result
    results.push(result.base64)
  }
  return results
})

const screenshots = 'test-results/board.collab.live/peer-colours'
await mkdir(screenshots, { recursive: true })

async function checkColour(kind, at, theme) {
  const mark = kit.locator('[data-mark="' + kind + '"]').first()
  await mark.waitFor({ state: 'visible' })
  const bounds = await mark.boundingBox()
  assert(Math.abs(bounds.x - at.x) < 85 && Math.abs(bounds.y - at.y) < 50, kind + ' locates the shape')
  if (kind === 'caret') assert.equal(await mark.textContent(), ada.name)
  const clip = { ...bounds }
  if (kind === 'caret') {
    const flag = await mark.locator('.kui-collaborator-flag').boundingBox()
    const x = Math.min(flag.x, bounds.x)
    const y = Math.min(flag.y, bounds.y)
    Object.assign(clip, { x, y, width: Math.max(flag.x + flag.width, bounds.x + bounds.width) - x, height: Math.max(flag.y + flag.height, bounds.y + bounds.height) - y })
  }
  const bytes = await page.screenshot({ clip, path: screenshots + '/' + process.argv[2] + '-' + theme + '-' + kind + '.png' })
  const count = await page.evaluate(async data => {
    const image = new Image()
    image.src = 'data:image/png;base64,' + data
    await image.decode()
    const canvas = document.createElement('canvas')
    canvas.width = image.width
    canvas.height = image.height
    const ctx = canvas.getContext('2d')
    ctx.drawImage(image, 0, 0)
    const rgba = ctx.getImageData(0, 0, canvas.width, canvas.height).data
    let pixels = 0
    for (let i = 0; i < rgba.length; i += 4) {
      if (rgba[i] === 189 && rgba[i + 1] === 71 && rgba[i + 2] === 118) pixels++
    }
    return pixels
  }, bytes.toString('base64'))
  assert(count >= 4, kind + ' screenshot contains the assigned colour')
}

await h.run([
  ['colours and refusal', async () => {
    const [id] = await h.fresh([shape(200), shape(480)])
    const pageId = await h.personPage()
    const at = await h.centre(id)
    await page.mouse.click(at.x, at.y)
    assert(await until(() => page.evaluate(id => window.devHost.presences.at(-1)?.selection.includes(id), id)), 'selection is shared')
    const scope = scopes(pageId, id)
    for (const theme of ['light', 'dark']) {
      await page.evaluate(theme => window.devHost.setScheme(theme), theme)
      await setPeers([], [])
      const before = await outputs()
      assert(before.every(value => typeof value === 'string' && value.length > 0))
      for (const kind of ['selection', 'lease', 'caret']) {
        const peer = { ...ada, selection: kind === 'selection' ? [id] : [] }
        if (kind === 'caret') peer.caret = { object: id, field: 'text', offset: 2 }
        await setPeers([peer], kind === 'lease' ? [held(scope)] : [])
        await checkColour(kind, at, theme)
      }
      await setPeers([{ ...ada, selection: [id] }], [held(scope)])
      assert.deepEqual(await outputs(), before, 'peer marks leave thumbnail, exports and print bytes identical')
      await page.emulateMedia({ media: 'print' })
      assert(await kit.locator('[data-mark=lease]').isHidden())
      await page.emulateMedia({ media: 'screen' })
    }
    await board(() => {
      window.boardNotices = []
      const post = MessagePort.prototype.postMessage
      MessagePort.prototype.postMessage = function (message, ...rest) {
        if (message?.method === 'host/notify') window.boardNotices.push(message.params)
        return post.call(this, message, ...rest)
      }
    })
    // The setup's edits (`h.fresh`) are saved on their own a moment after the last change (the
    // editor's autosave), and the host's status line then reads `revision N`. Let that save land
    // first, so the status line read below is the refusal's and not the setup's save.
    assert(await until(() => page.evaluate(() => window.devHost.changes.at(-1)?.dirty === false)), 'the setup is saved before the drag')
    const before = await version()
    const history = await h.inspect()
    await h.drag(at, { x: at.x + 60, y: at.y + 20 })
    assert(await until(() => board(() => window.boardNotices.some(n => n.title.includes('Ada') && n.color === '#bd4776'))), 'refusal names Ada in her colour')
    assert.match(await page.locator('#status').textContent(), /Ada/)
    assert.equal(await page.locator('#status span').evaluate(el => getComputedStyle(el).color), 'rgb(189, 71, 118)')
    assert.deepEqual(await version(), before)
    assert.equal(await board(() => window.kitBoard.gesture()), null)
    await page.keyboard.press('Delete')
    assert.deepEqual(await version(), before)
    const reorder = await guardedAgent([{ command: 'arrange.bringToFront', params: { ids: [id] } }])
    assert.equal(reorder.completed.length, 0, 'the stack command respects an edited object')
    assert.deepEqual(await version(), before)
    assert.deepEqual(await h.selection(), [id], 'refusal keeps the selection')
    const after = await h.inspect()
    assert.deepEqual([after.canUndo, after.canRedo], [history.canUndo, history.canRedo])
    await setPeers([], [])
  }],
  ['container and descendant', async () => {
    await setPeers([], [])
    const ids = await h.fresh([shape(180), shape(480)])
    const group = await h.ai([{ command: 'arrange.group', params: { ids } }])
    const groupId = group.completed[0].result.id
    const pageId = await h.personPage()
    await setPeers([ada], [held(scopes(pageId, ids[1]))])
    const before = await version()
    const move = await guardedAgent([{ command: 'element.transform', params: { ids: [groupId], dx: 10, dy: 0 } }])
    assert.equal(move.completed.length, 0, 'held member prevents moving the group')
    assert.deepEqual(await version(), before)
    await setPeers([ada], [held(scopes(pageId, groupId))])
    const del = await guardedAgent([{ command: 'edit.delete', params: { ids: [ids[0]] } }])
    assert.equal(del.completed.length, 0, 'held group prevents deleting a member')
    assert.deepEqual(await version(), before)
    await setPeers([], [])
  }],
  ['ordered receive during a gesture and composition', async () => {
    await setPeers([], [])
    const [a, b] = await h.fresh([shape(200), shape(480)])
    assert.deepEqual(await h.shown(), [a, b], 'the starting page shows both fixtures')
    const capabilities = await page.evaluate(() => window.devHost.connection().capabilities)
    assert(capabilities.includes('live-editing'), 'Board advertises live-editing when the engine opens')
    assert(capabilities.includes('touched-objects'), 'Board advertises touched objects for author history')
    await page.evaluate(async () => {
      const c = window.devHost.connection()
      const pending = await c.live.export()
      await c.live.accept(1, pending.changes)
      await c.save()
    })
    await page.evaluate(async () => {
      const host = window.devHost
      const name = 'Sample.kboard'
      const { default: init, BoardDocument } = await import('/engine/kition_board_kit.js')
      await init()
      const { snapshot, blobs } = host.history.kdmState(name)
      const writer = BoardDocument.openWithKdmState(name, new Uint8Array(), new Uint8Array(snapshot), new Uint8Array(blobs))
      const live = host.connection().live
      if (!live) throw Error('Board must negotiate live-editing')
      writer.startLive(1n)
      let seq = 1
      window.sendBoardEdit = async (command, params) => {
        writer.execute(command, JSON.stringify(params))
        const changes = writer.exportLive()
        const batch = changes.slice().buffer
        writer.acceptLive(BigInt(++seq), changes)
        await live.receive(seq, batch, writer.blobs().buffer)
      }
    })
    const send = (command, params) => page.evaluate(([cmd, args]) => window.sendBoardEdit(cmd, args), [command, params])
    assert.deepEqual(await h.shown(), [a, b], 'acknowledgement preserves the visible page')
    const at = await h.centre(a)
    await h.drag(at, { x: at.x + 55, y: at.y + 20 }, { mid: async () => {
      await send('element.setText', { id: b, text: 'remote' })
      assert.equal((await board(() => window.kitBoard.gesture()))?.phase, 'dragging')
    } })
    assert(await until(async () => (await h.storedOne(a)).frame.x !== 200))
    const moved = await h.centre(a)
    await page.mouse.dblclick(moved.x, moved.y)
    const editor = kit.getByTestId('board-text-editor')
    await editor.waitFor()
    await editor.evaluate(el => { el.setSelectionRange(1, 2); el.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true, data: '漢' })) })
    const view = await board(() => window.kitBoard.viewport())
    await send('element.setText', { id: b, text: 'remote again' })
    assert.deepEqual(await editor.evaluate(el => [document.activeElement === el, el.selectionStart, el.selectionEnd, el.value]), [true, 1, 2, 'Team'])
    assert.deepEqual(await board(() => window.kitBoard.viewport()), view)
    await page.keyboard.press('Enter')
    assert(await editor.isVisible(), 'composition remains active')
    assert.equal(await editor.inputValue(), 'Team', 'candidate Enter preserves the composed field')
    await editor.evaluate(el => el.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true })))
    await editor.press('End')
    await page.keyboard.type('!')
    await until(async () => (await h.storedOne(a)).text === 'Team!')
    assert.equal((await h.storedOne(a)).text, 'Team!', 'typing reaches the live document with the editor still open')
    await send('element.setText', { id: a, text: 'Team?' })
    assert(await until(async () => (await editor.inputValue()) === 'Team?!'), 'the open label keeps both edits at one gap')
    if (process.argv[2] === 'chromium') {
      const ime = await page.context().newCDPSession(page)
      await editor.evaluate(el => el.setSelectionRange(el.value.length, el.value.length))
      await ime.send('Input.imeSetComposition', { text: '漢', selectionStart: 1, selectionEnd: 1 })
      assert.equal(await editor.inputValue(), 'Team?!漢')
      await send('element.setText', { id: a, text: 'New Team?' })
      assert.equal(await editor.inputValue(), 'Team?!漢', 'preedit survives an incoming change to its own label')
      await ime.send('Input.insertText', { text: '漢' })
      await until(async () => (await h.storedOne(a)).text === 'New Team?!漢')
      assert.equal((await h.storedOne(a)).text, 'New Team?!漢')
      await ime.detach()
    }
    await send('edit.delete', { ids: [a] })
    assert(await until(() => editor.isHidden()), 'remote deletion closes the field')
    assert(!(await h.selection()).includes(a))
    assert(await until(() => page.locator('#status').textContent().then(s => /removed|deleted/i.test(s))))
  }],
  // A drag holds its lease from the threshold to the release, a nudge run until the last key-up. If
  // the lease expired meanwhile (the connection was down for more than 20 s), the commit asks for it
  // again; when someone else holds it now or the host cannot be reached, nothing is written and the
  // preview goes (L2).
  ['a held gesture confirms its lease before it commits', async () => {
    await setPeers([], [])
    await board(() => {
      if (window.boardLeaseTap) return
      window.boardLeaseTap = true
      window.leaseNotices = []
      const post = MessagePort.prototype.postMessage
      MessagePort.prototype.postMessage = function (message, ...rest) {
        if (message?.method === 'host/notify') window.leaseNotices.push(message.params)
        // The host cannot be reached: every lease request fails as a lost connection does.
        if (message?.method === 'host/leaseAcquire' && window.boardOffline) message = { ...message, method: 'host/leaseAcquireOffline' }
        return post.call(this, message, ...rest)
      }
    })
    const notices = () => board(() => window.leaseNotices.splice(0))
    // What the kit hears as the document's leases (the host's own list is unchanged).
    const heard = leases => page.evaluate(leases => window.devHost.connection().leasesChanged(leases), leases)
    // The preview follows the pointer (or the keys) only once the lease is granted.
    const rest = new Map()
    const placed = async id => rest.set(id, (await h.drawnBox(id)).x0)
    const previewed = async id => (await h.drawnBox(id)).x0 > rest.get(id) + 0.5
    const unchanged = async (id, why) => {
      assert.equal(await board(() => window.kitBoard.gesture()), null, why + ': the gesture is over')
      assert.equal((await h.storedOne(id)).frame.x, 200, why + ': nothing was written')
      assert(await until(async () => !(await previewed(id))), why + ': the preview went back')
    }
    const refusedDrag = async (why, mid, notice) => {
      await setPeers([], [])
      const [id] = await h.fresh([shape(200)])
      await placed(id)
      const scope = scopes(await h.personPage(), id)
      const at = await h.centre(id)
      await notices()
      const before = await version()
      await h.drag(at, { x: at.x + 60, y: at.y + 20 }, { mid: async () => {
        assert(await until(() => previewed(id)), why + ': the drag holds its lease')
        await mid(scope)
      } })
      assert(await until(async () => (await notices()).some(n => notice.test(n.title))), why + ': the person is told')
      assert.deepEqual(await version(), before, why + ': the version did not move')
      await unchanged(id, why)
      await board(() => { window.boardOffline = false })
      await setPeers([], [])
    }

    // Still held at the release: the drag commits.
    {
      const [id] = await h.fresh([shape(200)])
      await placed(id)
      const at = await h.centre(id)
      await h.drag(at, { x: at.x + 60, y: at.y + 20 }, { mid: async () => assert(await until(() => previewed(id)), 'the drag holds its lease') })
      assert(await until(async () => (await h.storedOne(id)).frame.x > 200), 'a drag still holding its lease commits')
    }
    // The kit hears that the lease is now Ada's.
    await refusedDrag('Ada holds it now', scope => setPeers([ada], [held(scope)]).then(() => heard([held(scope)])), /^Ada is editing this object$/)
    // The lease expired (the kit's list no longer has it) and the host gives it to Ada: asked again, refused.
    await refusedDrag('expired and taken', scope => setPeers([ada], [held(scope)]).then(() => heard([])), /^Ada is editing this object$/)
    // The lease expired and the host cannot be reached.
    await refusedDrag('expired and offline', () => heard([]).then(() => board(() => { window.boardOffline = true })), /cannot be reached/)

    // A nudge run: still held, it lands; taken by Ada before the key-up, nothing is written.
    for (const taken of [false, true]) {
      await setPeers([], [])
      const [id] = await h.fresh([shape(200)])
      await placed(id)
      const scope = scopes(await h.personPage(), id)
      const at = await h.centre(id)
      await page.mouse.click(at.x, at.y)
      assert(await until(async () => (await h.selection()).includes(id)))
      await notices()
      const before = await version()
      await page.keyboard.down('ArrowRight')
      assert(await until(() => previewed(id)), 'the nudge run holds its lease')
      if (taken) {
        await setPeers([ada], [held(scope)])
        await heard([])
      }
      await page.keyboard.up('ArrowRight')
      if (!taken) {
        assert(await until(async () => (await h.storedOne(id)).frame.x === 201), 'a nudge still holding its lease lands')
        continue
      }
      assert(await until(async () => (await notices()).some(n => n.title === 'Ada is editing this object')), 'nudge: the person is told')
      assert.deepEqual(await version(), before, 'nudge: the version did not move')
      await unchanged(id, 'nudge')
    }
    await setPeers([], [])
  }],
  ['matching checkpoint opens quietly', async () => {
    await page.addInitScript(() => {
      window.boardOpenId = crypto.randomUUID()
      window.boardChanges = 0
      const post = MessagePort.prototype.postMessage
      MessagePort.prototype.postMessage = function (message, ...rest) {
        if (message?.method === 'kdmState/changed') window.boardChanges++
        return post.call(this, message, ...rest)
      }
    })
    const reopen = async () => {
      const previous = await kit.locator('body').evaluate(() => window.boardOpenId)
      await page.evaluate(() => window.devHost.reload())
      await kit.getByTestId('board-canvas').waitFor()
      await page.waitForFunction(previous => document.querySelector('#kit').contentWindow.boardOpenId !== previous && document.querySelector('#kit').contentWindow.boardChanges !== undefined &&
        document.querySelector('#kit').contentWindow.kitBoard && document.getElementById('status').textContent.includes(' open in '), previous)
    }
    await reopen()
    await h.ai([{ command: 'page.add', params: { name: 'Checkpoint page' } }])
    assert(await until(() => kit.locator('body').evaluate(() => window.boardChanges > 0)))
    await page.evaluate(async () => {
      const c = window.devHost.connection()
      await c.live.accept(1, (await c.live.export()).changes)
      await c.save()
    })
    const saved = await version()
    await reopen()
    assert.deepEqual(await version(), saved)
    assert.equal(await kit.locator('body').evaluate(() => window.boardChanges), 0)
    assert.equal(await page.evaluate(async () => (await window.devHost.connection().live.export()).changes.byteLength), 0)
  }],
])

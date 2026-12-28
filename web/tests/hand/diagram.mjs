// Diagrams by hand: node tests/hand/diagram.mjs [chromium|webkit] [scenario ...]
// Real mouse and keyboard events only. The selection bar shows next to a selected shape
// without covering it or its handles (below it when there is no room above, or when above would
// cover a neighbour); a red fill from the bar is one element.style that one Undo takes back, and the
// keys are the canvas's again; a selected connector becomes an elbow and takes another arrowhead; a
// selection of three is aligned left; the bar is gone while a shape is dragged and while a text box
// is open; the style panel's first line says what it styles (a hint, "1 shape", "1 connector", "1 sticky
// note", "2 elements", what a drawing tool makes next), its sections follow the context and nothing in
// it passes its content box, and the rail's Shape button opens the shape picker beside the rail,
// whose picked shape the tool draws; a picker cell dragged onto the canvas makes that shape where it
// was let go; the hint on an empty page; the shortcuts
// (? and the More menu's Keyboard shortcuts); tool lock (Q). Connectors: near a shape's edge the select
// tool shows its four side midpoints, and the connector tool over a shape outlines it with its own
// outline; an end within 16 px of a midpoint snaps to it; the line being drawn is the engine's own
// connector with its arrowhead and is the route it then commits; a connector drawn from a handle
// takes the default route and, let go on the empty canvas, ends free there; a re-attached end
// keeps the label; a bend added from a segment's middle point and removed by a double-click; an
// elbow's segment moved sideways; a connector with two free ends dragged whole; the connectors of a
// moving shape drawn live on the route they keep after the drop; a deleted shape leaves its
// connector's end free where it was. Mind maps, pen and eraser: the arrow keys go from a
// node to its parent, child or sibling (nothing moves); Delete takes a node with everything below it
// and its branches in one undo step and selects its parent; Space folds and unfolds a branch (a Space
// held for a pan does not); a node dragged onto another goes under it, dragged between two siblings
// takes that place, with a drop indicator while dragged, and let go elsewhere the map stays as it
// was; a click on a branch selects nothing and a branch gets no handles; the pen's line while drawing
// has the stroke's own colour, width and opacity, and a click leaves a dot; the eraser is a round
// cursor, what it touches fades and goes on release in one undo step. Tidy up: several
// shapes heaped on each other with connectors, selected with a marquee, are laid out from the
// selection bar's Align menu (Tidy up, one layout.apply): none overlaps another, no connector is
// drawn through a shape it does not join, the keys are the canvas's again, and one Undo puts the
// heap back; with nothing selected, Arrange › Tidy up lays out the page's connected shapes and
// leaves a shape joined to nothing where it is. From text: Insert › From text… opens the
// dialog from the menu with the outline example and its preview drawn by the engine; a line the
// outline does not understand shows its line number over the dimmed last preview and Insert waits;
// fixed, Cmd/Ctrl+Enter places the mind map at the centre of the view, selected, the keys the
// canvas's again, and one Undo takes it away; the Mermaid example the same way with a frame, a
// `click` line refused with its line number, and the Insert button.
// A bar menu closed with Escape gives the keys back to the canvas (the next Escape clears the
// selection, a tool letter picks its tool); a web address typed or pasted whole into the link
// card's dialog, after the "https://" it starts with, is kept once; the menus and their commands
// read in Chinese when the editor opens in zh-CN; and the Insert menu lists the rail's tools in the
// rail's order (each picks its tool; Card and Picture pick a file) then From text… and From
// preset…, and the Page menu's commands start on the page shown.
// The eraser takes only ink (shapes, a group, a connector stay and do not fade); Mermaid styling lines are left out
// and counted under the preview (in English and in Chinese) while a `click` line is still refused;
// a selected connector's segment middle point keeps off its label; a dragged mind-map node is drawn
// over the other nodes; a diagram from text goes into free space near the middle of the view and
// the view shows it whole. The menus: the top bar holds no button of the board's own; Edit's Cut,
// Copy, Paste, Duplicate, Delete and Select all; Arrange › Order's four rows; the Page menu's rows;
// View's zoom rows and its Minimap and Style panel toggles. Later stages add their scenarios to
// this file.
// The cases under cases/board.editor.* and cases/regressions name these scenarios.
import { open } from './harness.mjs'

const which = process.argv[2] ?? 'chromium'
const h = await open(which)
const { page, kit, mod, step, until, board, ai, screen, boxOf, centre, testid, selection, tool, editorOpen, storedOne, near, fmt, fresh, drag } = h

/** A connector made by the agent on the person's page; answers its id once the canvas shows it. */
const connectorOf = async (params) => {
  const made = await ai([{ command: 'connector.add', params: { page: await h.personPage(), ...params } }])
  const id = made.completed[0].result.id
  await until(async () => (await h.shown()).includes(id))
  return id
}
/** The engine's route of a stored connector (its corners). */
const routeOf = async (id) => (await board((id) => window.kitBoard.routes({ connectors: [{ id }] }), id))[0] ?? null
const hint = () => board(() => window.kitBoard.connectHint())
const draft = () => board(() => window.kitBoard.draft())
const pts = (points) => JSON.stringify((points ?? []).map((p) => [Math.round(p.x * 10) / 10, Math.round(p.y * 10) / 10]))
const samePoints = (a, b, by = 0.5) => a != null && b != null && a.length === b.length && a.every((p, i) => near(p.x, b[i].x, by) && near(p.y, b[i].y, by))
/** Presses at `from`, moves in steps to `to` and holds there until the preview has the last position; answers the draft, then releases. */
const holdAndRelease = async (from, to, { steps = 12, settled } = {}) => {
  await page.mouse.move(from.x, from.y)
  await page.mouse.down()
  for (let i = 1; i <= steps; i += 1) await page.mouse.move(from.x + ((to.x - from.x) * i) / steps, from.y + ((to.y - from.y) * i) / steps)
  let last = null
  await until(async () => {
    const now = await draft()
    const ok = now != null && (!settled || (await settled(now))) && JSON.stringify(now) === JSON.stringify(last)
    last = now
    return ok
  })
  const held = { draft: last, hint: await hint(), live: await kit.getByTestId('board-live-line').count(), target: await kit.getByTestId('board-connect-target').count() }
  await page.mouse.up()
  return held
}
/** The connector made by the last gesture: the newest connector the canvas shows. */
const newConnector = async (before) => {
  let found = null
  await until(async () => {
    const now = await h.shown()
    for (const id of now) if (!before.includes(id) && (await storedOne(id))?.kind === 'connector') found = id
    return found != null
  })
  return found
}

const RECT = { kind: 'shape', frame: { x: 300, y: 300, width: 160, height: 100 } }
const bar = kit.getByTestId('board-selection-bar')
const barCount = () => bar.count()
/** A page rectangle of the first element with `testId`, or null. */
const rectOf = async (testId) => {
  const b = await kit.getByTestId(testId).first().boundingBox().catch(() => null)
  return b ? { x0: b.x, y0: b.y, x1: b.x + b.width, y1: b.y + b.height } : null
}
/** An element's board box as a page rectangle. */
const pageRect = async (id) => {
  const b = await boxOf(id)
  if (!b) return null
  const a = await screen(b.x0, b.y0)
  const c = await screen(b.x1, b.y1)
  return { x0: a.x, y0: a.y, x1: c.x, y1: c.y }
}
const intersects = (a, b) => a != null && b != null && a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
/** Selects `id` with a click on its middle; answers once the bar is shown. */
const select = async (id) => {
  const at = await centre(id)
  await page.mouse.click(at.x, at.y)
  await until(async () => JSON.stringify(await selection()) === JSON.stringify([id]))
  return until(async () => (await barCount()) === 1, 40)
}
/** Clicks the element with `testId` in the editor's frame by real mouse events. */
const press = async (testId) => {
  const at = await testid(testId)
  if (!at) return false
  await page.mouse.click(at.x, at.y)
  return true
}
/**
 * A mind map the agent makes on an empty page, growing right: root "Plan" with A (A1, A2 below it), B
 * and C; answers the nodes and their branches (`ea` is the branch into A), once the canvas shows them.
 */
const mindMap = async () => {
  await fresh([])
  const pageId = await h.personPage()
  const made = await ai([{ command: 'element.add', params: { page: pageId, elements: [{ kind: 'shape', shapeStyle: 'mindNode', mindMapDirection: 'right', frame: { x: 120, y: 300, width: 160, height: 60 }, text: 'Plan' }] } }])
  const root = made.completed[0].result.ids[0]
  const add = async (node, text) => {
    // The answer names the new node (`{id}`); its branch is the other element the step made, which
    // the canvas shows with it (once the canvas shows the node it grows from).
    await until(async () => (await h.shown()).includes(node))
    const before = await h.shown()
    const ran = await ai([{ command: 'mindmap.addChild', params: { id: node, text } }])
    const made = ran.completed[0].result.id
    let branch
    await until(async () => {
      const now = await h.shown()
      branch = now.find((id) => !before.includes(id) && id !== made)
      return now.includes(made) && branch != null
    })
    return { node: made, branch }
  }
  const a = await add(root, 'A')
  const b = await add(root, 'B')
  const c = await add(root, 'C')
  const a1 = await add(a.node, 'A1')
  const a2 = await add(a.node, 'A2')
  const m = { root, a: a.node, b: b.node, c: c.node, a1: a1.node, a2: a2.node, ea: a.branch, eb: b.branch, ec: c.branch, ea1: a1.branch, ea2: a2.branch }
  await until(async () => {
    const now = await h.shown()
    return Object.values(m).every((id) => now.includes(id))
  })
  await kit.getByTestId('board-canvas').focus()
  return m
}
/** The names of a map's nodes, for a failing check to print. */
const names = (m) => Object.fromEntries(Object.entries(m).map(([name, id]) => [id, name]))
/** Selects a node with a click on its middle. */
const clickNode = async (id) => {
  const at = await centre(id)
  await page.mouse.click(at.x, at.y)
  return until(async () => JSON.stringify(await selection()) === JSON.stringify([id]), 40)
}
/**
 * Presses on a mind-map node at `from`, moves in steps to `to` and holds there until the drop
 * indicator settles; answers what the canvas saw (the drop, the indicator, whether the node is drawn
 * under the pointer), then releases.
 */
const holdMind = async (id, from, to, steps = 12) => {
  const start = await h.drawnBox(id)
  await page.mouse.move(from.x, from.y)
  await page.mouse.down()
  for (let i = 1; i <= steps; i += 1) await page.mouse.move(from.x + ((to.x - from.x) * i) / steps, from.y + ((to.y - from.y) * i) / steps)
  let last
  await until(async () => {
    const now = JSON.stringify(await board(() => window.kitBoard.mindDrop()))
    const same = now === last
    last = now
    return same
  }, 20)
  const drop = await board(() => window.kitBoard.mindDrop())
  const indicator = await kit.getByTestId('board-mind-drop').count()
  const kind = indicator ? await kit.getByTestId('board-mind-drop').getAttribute('data-kind') : null
  const gesture = await board(() => window.kitBoard.gesture())
  // The node is drawn where the pointer took it (its fragment moved with the drag).
  const drawn = await h.drawnBox(id)
  const a = await h.toBoard({ x0: from.x, y0: from.y, x1: to.x, y1: to.y })
  await page.mouse.up()
  const moved = drawn && start ? { dx: drawn.x0 - start.x0, dy: drawn.y0 - start.y0 } : null
  const follows = gesture?.type === 'mindmove' && gesture.phase === 'dragging' && moved != null && near(moved.dx, a.x1 - a.x0, 3) && near(moved.dy, a.y1 - a.y0, 3)
  return { drop, indicator, kind, gesture, moved, pointer: { dx: a.x1 - a.x0, dy: a.y1 - a.y0 }, follows }
}
const focused = () => board(() => document.activeElement?.getAttribute('data-testid') ?? document.activeElement?.tagName ?? null)
/** Shapes heaped on each other, joined by connectors (made by the agent); answers their ids and the connectors'. */
const heap = async () => {
  const flow = (x, y, text) => ({ kind: 'shape', shapeStyle: 'flowNode', frame: { x, y, width: 140, height: 70 }, text })
  const ids = await fresh([flow(300, 200, 'One'), flow(350, 230, 'Two'), flow(320, 270, 'Three'), flow(280, 250, 'Four')])
  const links = []
  for (const [a, b] of [[0, 1], [1, 2], [2, 3], [0, 3]]) links.push(await connectorOf({ start: { element: ids[a] }, end: { element: ids[b] }, style: { connectorKind: 'elbow' } }))
  await kit.getByTestId('board-canvas').focus()
  return { ids, links }
}
/** What the From text dialog shows: its preview's state, the error and its line, the counts, Insert. */
const ttd = () =>
  board(() => {
    const q = (id) => document.querySelector(`[data-testid="${id}"]`)
    const preview = q('board-ttd-preview')
    const insert = q('board-ttd-insert')
    return {
      open: q('board-ttd-source') != null,
      state: preview?.getAttribute('data-state') ?? null,
      svg: preview?.querySelector('svg') != null,
      dimmed: q('board-ttd-svg')?.classList.contains('board-ttd-dimmed') ?? null,
      error: q('board-ttd-error')?.textContent ?? null,
      line: q('board-ttd-error')?.getAttribute('data-line') ?? null,
      counts: q('board-ttd-counts')?.textContent ?? '',
      insert: insert ? !insert.disabled : null,
      text: q('board-ttd-source')?.value ?? null,
    }
  })
/** Opens Insert › From text… from the menu; answers whether the dialog opened. */
const openFromText = async () => {
  await kit.getByTestId('ribbon-tab-Insert').click()
  const row = kit.getByTestId('board-control-diagram.fromText')
  const listed = await until(async () => (await row.count()) === 1, 40)
  if (listed) await row.click()
  return listed && (await until(async () => (await ttd()).open, 40))
}
/** Puts the caret at the end of the dialog's text and types `text` by real keys. */
const typeAtEnd = async (text) => {
  await board(() => {
    const area = document.querySelector('[data-testid="board-ttd-source"]')
    area.focus()
    area.setSelectionRange(area.value.length, area.value.length)
  })
  await page.keyboard.type(text)
}
/** The middle of the canvas's view as a board point. */
const viewMiddle = async () => {
  const v = await board(() => window.kitBoard.viewport())
  const box = await h.svgBox()
  return { x: v.x + box.width / v.zoom / 2, y: v.y + box.height / v.zoom / 2 }
}
/** The board box around `ids`. */
const around = async (ids) => {
  const boxes = (await Promise.all(ids.map(boxOf))).filter(Boolean)
  return boxes.length ? boxes.reduce((a, b) => ({ x0: Math.min(a.x0, b.x0), y0: Math.min(a.y0, b.y0), x1: Math.max(a.x1, b.x1), y1: Math.max(a.y1, b.y1) })) : null
}
/** Pairs of `boxes` that overlap, by index. */
const overlaps = (boxes) => boxes.flatMap((a, i) => boxes.slice(i + 1).flatMap((b, j) => (intersects(a, b) ? [[i, i + 1 + j]] : [])))
/** Whether segment p–q passes through the inside of box r (shrunk by 1). */
const through = (p, q, r) => {
  const box = { x0: r.x0 + 1, y0: r.y0 + 1, x1: r.x1 - 1, y1: r.y1 - 1 }
  let t0 = 0
  let t1 = 1
  for (const [d, e] of [[-(q.x - p.x), p.x - box.x0], [q.x - p.x, box.x1 - p.x], [-(q.y - p.y), p.y - box.y0], [q.y - p.y, box.y1 - p.y]]) {
    if (d === 0) {
      if (e < 0) return false
      continue
    }
    const t = e / d
    if (d < 0) t0 = Math.max(t0, t)
    else t1 = Math.min(t1, t)
    if (t0 > t1) return false
  }
  return t1 - t0 > 1e-9
}
/** The connectors among `links` drawn (by the engine's route) through a shape of `ids` they do not join. */
const crossing = async (ids, links) => {
  const boxes = await Promise.all(ids.map(boxOf))
  const out = []
  for (const link of links) {
    const route = await routeOf(link)
    const ends = [route?.start?.target, route?.end?.target]
    const points = route?.points ?? []
    for (let i = 1; i < points.length; i += 1) {
      const [p, q] = [points[i - 1], points[i]].map((point) => (Array.isArray(point) ? { x: point[0], y: point[1] } : point))
      ids.forEach((id, at) => {
        if (!ends.includes(id) && through(p, q, boxes[at])) out.push(`${link} through ${id}`)
      })
    }
  }
  return out
}

await h.run([
  ['setup', async () => {
    await h.newPage()
  }],
  // A bar next to the selection; it covers neither the shape nor its handles.
  ['bar-shows', async () => {
    const [shape] = await fresh([RECT])
    const shown = await select(shape)
    const barBox = await rectOf('board-selection-bar')
    const shapeBox = await pageRect(shape)
    const handles = await Promise.all(['board-handle-rotate', 'board-connect-north', 'board-handle-north', 'board-handle-north-east'].map(rectOf))
    step('selecting a shape shows the selection bar above it', shown && barBox && shapeBox && barBox.y1 <= shapeBox.y0 && (await bar.getAttribute('data-side')) === 'above', `bar ${fmt(barBox)} shape ${fmt(shapeBox)}`)
    step('the bar covers neither the shape nor its handles', !intersects(barBox, shapeBox) && handles.every((handle) => handle && !intersects(barBox, handle)), `bar ${fmt(barBox)} handles ${handles.map(fmt).join(' ')}`)
    const middle = (barBox.x0 + barBox.x1) / 2
    step('the bar is centred on the selection', near(middle, (shapeBox.x0 + shapeBox.x1) / 2, 2), `${middle} vs ${(shapeBox.x0 + shapeBox.x1) / 2}`)
    const names = await bar.evaluate((node) => [...node.querySelectorAll('[data-testid]')].map((item) => item.getAttribute('data-testid')))
    step('a shape gets fill, text and line colour, text size and more', ['board-bar-fill', 'board-bar-stroke', 'board-bar-size-down', 'board-bar-size-up', 'board-bar-more'].every((name) => names.includes(name)) && !names.includes('board-bar-route-elbow') && !names.includes('board-bar-align'), JSON.stringify(names))
    await page.keyboard.press('Escape')
    step('Escape clears the selection and the bar goes', await until(async () => (await barCount()) === 0, 20))
    // With no room above the shape, the bar goes below it.
    const [top] = await fresh([{ ...RECT, frame: { ...RECT.frame, x: 300, y: 10 } }])
    await select(top)
    const under = await rectOf('board-selection-bar')
    const topBox = await pageRect(top)
    step('with no room above, the bar is below the shape', under && topBox && under.y0 >= topBox.y1 && (await bar.getAttribute('data-side')) === 'below', `bar ${fmt(under)} shape ${fmt(topBox)}`)
  }],
  // Above would cover the shape just over the selection: the bar goes below (a mind map's branches).
  ['bar-avoids', async () => {
    const [, lower] = await fresh([{ ...RECT, frame: { x: 300, y: 200, width: 160, height: 60 } }, { ...RECT, frame: { x: 300, y: 290, width: 160, height: 60 } }])
    await select(lower)
    const barBox = await rectOf('board-selection-bar')
    const upper = (await h.shown()).find((id) => id !== lower)
    step('the bar does not cover the shape above the selection', !intersects(barBox, await pageRect(upper)) && (await bar.getAttribute('data-side')) === 'below', `bar ${fmt(barBox)} upper ${fmt(await pageRect(upper))}`)
    const upperAt = await centre(upper)
    await page.mouse.click(upperAt.x, upperAt.y)
    step('so a click on that shape selects it', await until(async () => JSON.stringify(await selection()) === JSON.stringify([upper]), 20), JSON.stringify(await selection()))
  }],
  // A red fill from the bar, one element.style; one Undo takes it back; the keys stay the canvas's.
  ['bar-fill', async () => {
    const [shape] = await fresh([RECT])
    await select(shape)
    await press('board-bar-fill')
    const swatch = await until(async () => (await kit.getByTestId('board-bar-fill-red').count()) === 1, 20)
    await press('board-bar-fill-red')
    const red = await until(async () => (await storedOne(shape))?.fillColor?.preset === 'red')
    const drawn = await until(async () => board((id) => document.querySelector(`[data-testid="board-elements"] [data-id="${id}"]`)?.innerHTML.includes('--kb-fill-red') ?? false, shape), 40)
    step('a red fill from the bar turns the shape red, drawn by the engine', swatch && red && drawn, `${JSON.stringify(await storedOne(shape))?.slice(0, 160)}`)
    step('the keys are the canvas\'s again after the choice', (await focused()) === 'board-canvas', `${await focused()}`)
    await page.keyboard.press(`${mod}+z`)
    const undone = await until(async () => (await storedOne(shape))?.fillColor == null)
    step('one Undo takes the fill back', undone && JSON.stringify(await selection()) === JSON.stringify([shape]), JSON.stringify(await storedOne(shape))?.slice(0, 160))
    await press('board-bar-size-up')
    const larger = await until(async () => ((await storedOne(shape))?.fontSize ?? 0) > 16)
    step('the bar\'s larger text is one element.style', larger, JSON.stringify((await storedOne(shape))?.fontSize))
  }],
  // A selected connector becomes an elbow from the bar, and takes another arrowhead.
  ['bar-connector', async () => {
    const pageId = await h.personPage()
    await fresh([])
    const made = await ai([{ command: 'connector.add', params: { page: pageId, start: { point: [200, 300] }, end: { point: [600, 300] }, style: { connectorKind: 'straight' } } }])
    const connector = made.completed[0].result.id
    await until(async () => (await h.shown()).includes(connector))
    const mid = await screen(400, 300)
    await page.mouse.click(mid.x, mid.y)
    await until(async () => JSON.stringify(await selection()) === JSON.stringify([connector]))
    const shown = await until(async () => (await barCount()) === 1 && (await kit.getByTestId('board-bar-route-elbow').count()) === 1, 40)
    step('a selected connector shows its route and arrowheads on the bar', shown && (await kit.getByTestId('board-bar-fill').count()) === 0 && (await kit.getByTestId('board-bar-end').count()) === 1)
    await press('board-bar-route-elbow')
    const elbow = await until(async () => (await storedOne(connector))?.connectorKind === 'elbow')
    step('the bar makes the connector an elbow', elbow && (await kit.getByTestId('board-bar-route-elbow').getAttribute('aria-pressed')) === 'true', JSON.stringify(await storedOne(connector))?.slice(0, 200))
    await press('board-bar-end')
    await until(async () => (await kit.getByTestId('board-bar-end-dot').count()) === 1, 20)
    await press('board-bar-end-dot')
    step('and gives its end a dot', await until(async () => (await storedOne(connector))?.endArrowhead === 'dot'), JSON.stringify((await storedOne(connector))?.endArrowhead))
  }],
  // Several selected, align left from the bar; one Undo.
  ['bar-align', async () => {
    const ids = await fresh([
      { ...RECT, frame: { x: 200, y: 160, width: 120, height: 70 } },
      { ...RECT, frame: { x: 420, y: 280, width: 120, height: 70 } },
      { ...RECT, frame: { x: 300, y: 400, width: 120, height: 70 } },
    ])
    await drag(await screen(150, 120), await screen(620, 520))
    await until(async () => (await selection()).length === 3)
    const shown = await until(async () => (await barCount()) === 1, 40)
    await press('board-bar-align')
    await until(async () => (await kit.getByTestId('board-bar-align-left').count()) === 1, 20)
    await press('board-bar-align-left')
    const aligned = await until(async () => (await Promise.all(ids.map(storedOne))).every((element) => near(element?.frame?.x, 200, 0.01)))
    step('several selected, the bar aligns their left edges', shown && aligned, JSON.stringify((await Promise.all(ids.map(storedOne))).map((element) => element?.frame)))
    await page.keyboard.press(`${mod}+z`)
    const back = await until(async () => near((await storedOne(ids[1]))?.frame?.x, 420, 0.01))
    step('one Undo puts them back', back, JSON.stringify((await storedOne(ids[1]))?.frame))
  }],
  // A bar menu closed with Escape gives the keys back to the canvas, as a choice in it does.
  ['bar-menu-escape', async () => {
    const [shape] = await fresh([RECT])
    await select(shape)
    await press('board-bar-fill')
    const opened = await until(async () => (await kit.getByTestId('board-bar-fill-red').count()) === 1, 20)
    await page.keyboard.press('Escape')
    const closed = await until(async () => (await kit.getByTestId('board-bar-fill-red').count()) === 0, 20)
    step('Escape closes the bar\'s menu and the shape stays selected', opened && closed && JSON.stringify(await selection()) === JSON.stringify([shape]), JSON.stringify(await selection()))
    step('and the keys are the canvas\'s again', await until(async () => (await focused()) === 'board-canvas', 20), `${await focused()}`)
    await page.keyboard.press('Escape')
    step('so the next Escape clears the selection', await until(async () => (await selection()).length === 0, 20), JSON.stringify(await selection()))
    await select(shape)
    await press('board-bar-more')
    await until(async () => (await kit.getByTestId('board-bar-duplicate').count()) === 1, 20)
    await page.keyboard.press('Escape')
    await until(async () => (await kit.getByTestId('board-bar-duplicate').count()) === 0, 20)
    await page.keyboard.press('n')
    step('and a tool letter picks its tool', await until(async () => (await tool()) === 'note', 20), `${await tool()} ${await focused()}`)
    await page.keyboard.press('Escape')
    await page.keyboard.press('Escape')
  }],
  // The bar is not there while the shape is dragged, nor while its text box is open.
  ['bar-hidden', async () => {
    const [shape] = await fresh([RECT])
    await select(shape)
    const at = await centre(shape)
    let during = null
    await drag(at, { x: at.x + 160, y: at.y + 80 }, { mid: async () => (during = await barCount()) })
    await until(async () => ((await boxOf(shape))?.x0 ?? 0) > 400)
    const after = await until(async () => (await barCount()) === 1, 40)
    step('the bar is absent during a drag and back after the drop', during === 0 && after, `during ${during}, after ${after}`)
    await page.mouse.dblclick((await centre(shape)).x, (await centre(shape)).y)
    await until(editorOpen, 40)
    step('while the text box is open, its own bar shows and the selection bar does not', (await barCount()) === 0 && (await kit.getByTestId('board-text-marks').count()) === 1)
    await page.keyboard.press('Escape')
    await until(async () => !(await editorOpen()), 20)
  }],
  // The style panel: its first line says what it styles, its sections follow the context, nothing in
  // it touches or passes its edges (16px in on each side); the shape picker opens beside the rail.
  ['panel-order', async () => {
    const STICKY = { kind: 'shape', shapeStyle: 'sticky', frame: { x: 560, y: 300, width: 160, height: 160 } }
    const [shape, sticky] = await fresh([RECT, STICKY])
    const connector = await connectorOf({ start: { element: shape }, end: { element: sticky } })
    const heading = () => kit.getByTestId('board-style-heading').textContent().catch(() => null)
    const sections = () => kit.locator('[data-testid="board-style-panel"] > [data-testid^="board-style-"].kui-panel-section').evaluateAll((nodes) => nodes.map((node) => node.dataset.testid.slice('board-style-'.length).replace(/-section$/, '')))
    /**
     * What of the panel lies outside its content box (16px in from each side): every control, swatch
     * grid and row by its border box, every text by its glyphs; and whether its body scrolls sideways.
     */
    const outside = () =>
      board(() => {
        const panel = document.querySelector('[data-testid="board-style"]')
        if (!panel) return ['no panel']
        const box = panel.getBoundingClientRect()
        const [left, right] = [box.left + 16 - 0.5, box.right - 16 + 0.5]
        const out = []
        const check = (what, r) => {
          if (r.width > 0 && r.height > 0 && (r.left < left || r.right > right)) out.push(`${what} ${Math.round(r.left - box.left)}..${Math.round(box.right - r.right)}`)
        }
        for (const node of panel.querySelectorAll('button, input, select, [role=slider], .kui-segmented, .kui-number-field, .kui-select, .board-swatches, .board-style-row')) check(node.dataset.testid ?? node.className ?? node.tagName, node.getBoundingClientRect())
        const walker = document.createTreeWalker(panel, NodeFilter.SHOW_TEXT)
        for (let text = walker.nextNode(); text; text = walker.nextNode()) {
          if (!text.textContent.trim()) continue
          const range = document.createRange()
          range.selectNodeContents(text)
          for (const r of range.getClientRects()) check(`text "${text.textContent.trim().slice(0, 12)}"`, r)
        }
        const body = panel.querySelector('.kui-panel-body')
        if (body && body.scrollWidth > body.clientWidth + 1) out.push(`body scrolls sideways ${body.scrollWidth} > ${body.clientWidth}`)
        return out
      })
    // Nothing selected, the select tool: a short hint, no shape library, a white panel 248px wide.
    await until(async () => (await heading()) === 'Select something to change its style.', 40)
    const look = await board(() => {
      const panel = document.querySelector('[data-testid="board-style"]')
      const probe = document.createElement('div')
      probe.style.background = 'var(--kit-surface)'
      document.body.append(probe)
      const surface = getComputedStyle(probe).backgroundColor
      probe.remove()
      return { width: panel?.getBoundingClientRect().width, background: panel ? getComputedStyle(panel).backgroundColor : null, surface }
    })
    step(
      'with nothing selected the panel shows a short hint and no shape library, on the white surface, 248px wide',
      (await heading()) === 'Select something to change its style.' && (await kit.locator('[data-testid="board-style"] [data-testid="board-shape-library"]').count()) === 0 && look.background === look.surface && look.width === 248,
      `${await heading()} ${JSON.stringify(look)}`,
    )
    // A selected shape: its count and kind, then Fill, Line, Text, Opacity; the fill swatches on the first screen.
    await select(shape)
    await until(async () => (await heading()) === '1 shape', 40)
    const fill = await rectOf('board-style-fillColor-white')
    step('a selected shape: "1 shape", then Fill, Line, Text and Opacity', (await heading()) === '1 shape' && JSON.stringify(await sections()) === JSON.stringify(['fill', 'line', 'text', 'opacity']), `${await heading()} ${JSON.stringify(await sections())}`)
    step('and the fill swatches are on the first screen without scrolling', fill && fill.y1 <= 900, fmt(fill))
    step('nothing of the panel passes its content box with a shape selected', (await outside()).length === 0, JSON.stringify(await outside()))
    // A selected connector: Line (with its route and ends), then Opacity.
    await page.keyboard.press('Escape')
    await until(async () => (await selection()).length === 0, 20)
    // The connector runs from the rectangle's middle (380, 350) toward the note's (640, 380): a click halfway.
    const onLine = await screen(510, 365)
    await page.mouse.click(onLine.x, onLine.y)
    await until(async () => JSON.stringify(await selection()) === JSON.stringify([connector]), 40)
    await until(async () => (await heading()) === '1 connector', 40)
    step('a selected connector: "1 connector", then Line and Opacity, its ends in Line', (await heading()) === '1 connector' && JSON.stringify(await sections()) === JSON.stringify(['line', 'opacity']) && (await kit.locator('[data-testid="board-style-line"] [data-testid="board-style-endArrowhead"]').count()) === 1, `${await heading()} ${JSON.stringify(await sections())}`)
    step('nothing of the panel passes its content box with a connector selected', (await outside()).length === 0, JSON.stringify(await outside()))
    // A selected sticky note: Fill (its colours) and Text only.
    await page.keyboard.press('Escape')
    await until(async () => (await selection()).length === 0, 20)
    await select(sticky)
    await until(async () => (await heading()) === '1 sticky note', 40)
    step('a selected sticky note: "1 sticky note", then Fill and Text', (await heading()) === '1 sticky note' && JSON.stringify(await sections()) === JSON.stringify(['fill', 'text']), `${await heading()} ${JSON.stringify(await sections())}`)
    step('nothing of the panel passes its content box with a sticky note selected', (await outside()).length === 0, JSON.stringify(await outside()))
    // A shape and a sticky note: "2 elements".
    const at = await centre(shape)
    await page.keyboard.down('Shift')
    await page.mouse.click(at.x, at.y)
    await page.keyboard.up('Shift')
    await until(async () => (await selection()).length === 2, 20)
    step('a shape and a sticky note: "2 elements"', await until(async () => (await heading()) === '2 elements', 40), `${await heading()}`)
    // A drawing tool: what it makes next.
    await page.keyboard.press('Escape')
    await until(async () => (await selection()).length === 0, 20)
    await page.keyboard.press('p')
    const pen = await until(async () => (await heading()) === 'New pen strokes use these styles' && (await kit.getByTestId('board-style-panel').getAttribute('data-target')) === 'defaults', 40)
    step('the pen: "New pen strokes use these styles", then Line and Opacity', pen && JSON.stringify(await sections()) === JSON.stringify(['line', 'opacity']), `${await heading()} ${JSON.stringify(await sections())}`)
    // The Shape button opens the picker beside the rail; a picked shape is what the tool draws.
    const button = await rectOf('board-tool-shape')
    await kit.locator('.kui-tool-rail [data-testid="board-tool-shape"]').click()
    await until(async () => (await kit.getByTestId('board-shape-picker').count()) === 1 && (await heading()) === 'New shapes use these styles', 40)
    const railBox = await rectOf('board-tool-rail')
    const pickerBox = await rectOf('board-shape-picker')
    step(
      'the Shape button opens the shape picker beside the rail, level with the button',
      railBox && pickerBox && button && pickerBox.x0 >= railBox.x1 && pickerBox.x0 <= railBox.x1 + 16 && Math.abs(pickerBox.y0 - button.y0) <= 8 && (await kit.locator('[data-testid="board-shape-picker"] [data-testid="board-library-rectangle"][aria-pressed=true]').count()) === 1,
      `rail ${fmt(railBox)} button ${fmt(button)} picker ${fmt(pickerBox)}`,
    )
    step('the shape tool: "New shapes use these styles", then Fill, Line, Text and Opacity', (await heading()) === 'New shapes use these styles' && JSON.stringify(await sections()) === JSON.stringify(['fill', 'line', 'text', 'opacity']), `${await heading()} ${JSON.stringify(await sections())}`)
    step('nothing of the panel passes its content box with the shape tool', (await outside()).length === 0, JSON.stringify(await outside()))
    await kit.locator('[data-testid="board-shape-picker"] [data-testid="board-library-hexagon"]').click()
    await until(async () => (await kit.getByTestId('board-shape-picker').count()) === 0, 20)
    const before = await h.shown()
    await drag(await screen(820, 120), await screen(960, 220))
    let made = null
    await until(async () => {
      made = (await h.shown()).find((id) => !before.includes(id)) ?? null
      return made != null
    })
    const drawn = made ? await storedOne(made) : null
    step('a shape picked in the picker is the one the tool draws', drawn?.kind === 'shape' && drawn?.shapeKind === 'hexagon', JSON.stringify(drawn)?.slice(0, 160))
    await page.keyboard.press('Escape')
    await page.keyboard.press('Escape')
    await page.keyboard.press('v')
    await until(async () => (await tool()) === 'select', 20)
  }],
  // A picker cell dragged onto the canvas makes that shape where it is let go.
  ['library-drag', async () => {
    await fresh([])
    const openPicker = async () => {
      await kit.locator('.kui-tool-rail [data-testid="board-tool-shape"]').click()
      return until(async () => (await kit.locator('[data-testid="board-shape-picker"] [data-testid^="board-library-"]').count()) === 44, 40)
    }
    await openPicker()
    const cell = await testid('board-library-diamond')
    const to = await screen(520, 380)
    await page.mouse.move(cell.x, cell.y)
    await page.mouse.down()
    const steps = 12
    for (let i = 1; i <= steps; i += 1) await page.mouse.move(cell.x + ((to.x - cell.x) * i) / steps, cell.y + ((to.y - cell.y) * i) / steps)
    const preview = await kit.locator('[data-testid="board-overlay"] .board-brush').count()
    await page.mouse.up()
    await until(async () => (await h.shown()).length === 1)
    const [made] = await h.shown()
    const element = made ? await storedOne(made) : null
    const box = made ? await boxOf(made) : null
    step(
      'a library cell dragged to the canvas makes that shape centred where it was let go',
      element?.shapeKind === 'diamond' && box && near((box.x0 + box.x1) / 2, 520, 2) && near((box.y0 + box.y1) / 2, 380, 2) && preview === 1,
      `${JSON.stringify(element)?.slice(0, 160)} ${fmt(box)} preview ${preview}`,
    )
    step('the new shape is selected, the tool is Select again and the picker closed', JSON.stringify(await selection()) === JSON.stringify([made]) && (await tool()) === 'select' && (await kit.getByTestId('board-shape-picker').count()) === 0, `${JSON.stringify(await selection())} ${await tool()}`)
    // A click on a cell still picks the shape tool.
    await openPicker()
    await kit.getByTestId('board-library-cylinder').click()
    step('a click on a cell still makes it the shape tool', await until(async () => (await tool()) === 'shape', 20), `${await tool()}`)
    await kit.getByTestId('board-canvas').focus()
    await page.keyboard.press('Escape')
    await page.keyboard.press('Escape')
  }],
  // Three sentences on an empty page, gone as soon as an element exists; presses go through.
  ['empty-hint', async () => {
    await fresh([])
    const hint = kit.getByTestId('board-empty-hint')
    const sentences = await hint.locator('p').count()
    const through = await hint.evaluate((node) => getComputedStyle(node).pointerEvents).catch(() => null)
    step('an empty page shows a hint of three sentences that presses go through', sentences === 3 && through === 'none', `${sentences} ${through}`)
    await page.keyboard.press('r')
    const at = await screen(400, 300)
    await page.mouse.click(at.x, at.y)
    const gone = await until(async () => (await h.shown()).length === 1 && (await hint.count()) === 0, 40)
    step('the hint goes once the page holds an element', gone, `${(await h.shown()).length} ${await hint.count()}`)
    await page.keyboard.press('Escape')
  }],
  // ? and the More menu's Keyboard shortcuts show the shortcuts; the keys come back to the canvas.
  ['shortcuts', async () => {
    await fresh([RECT])
    await page.keyboard.press('?')
    const opened = await until(async () => (await kit.getByTestId('board-shortcuts').count()) === 1, 20)
    const text = opened ? await kit.getByTestId('board-shortcuts').textContent() : ''
    step('? shows the keyboard shortcuts', opened && text.includes('Undo') && text.includes('Tool lock'), text.slice(0, 120))
    await page.keyboard.press('Escape')
    await until(async () => (await kit.getByTestId('board-shortcuts').count()) === 0, 20)
    await page.keyboard.press('n')
    step('closed, the keys go to the canvas again', await until(async () => (await tool()) === 'note', 20), `${await tool()}`)
    await page.keyboard.press('Escape')
    await kit.getByTestId('board-more').click()
    await kit.getByTestId('board-shortcuts-open').click()
    step("the More menu's Keyboard shortcuts shows them too", await until(async () => (await kit.getByTestId('board-shortcuts').count()) === 1, 20))
    await page.keyboard.press('Escape')
    await until(async () => (await kit.getByTestId('board-shortcuts').count()) === 0, 20)
  }],
  // Tool lock (Q) keeps the drawing tool after each shape.
  ['tool-lock', async () => {
    await fresh([])
    await page.keyboard.press('q')
    const on = await until(async () => (await kit.getByTestId('board-tool-lock').count()) === 1, 20)
    await page.keyboard.press('r')
    await drag(await screen(100, 100), await screen(220, 180))
    await until(async () => (await h.shown()).length === 1)
    const kept = (await tool()) === 'shape'
    await drag(await screen(300, 100), await screen(420, 180))
    await until(async () => (await h.shown()).length === 2)
    step('with tool lock on, the shape tool stays after each shape', on && kept && (await tool()) === 'shape' && (await h.shown()).length === 2, `lock ${on}, tool ${await tool()}, ${(await h.shown()).length} shapes`)
    await page.keyboard.press('q')
    const off = await until(async () => (await kit.getByTestId('board-tool-lock').count()) === 0, 20)
    await drag(await screen(500, 100), await screen(620, 180))
    await until(async () => (await h.shown()).length === 3)
    step('Q again turns it off: back to Select after the next shape', off && (await until(async () => (await tool()) === 'select', 20)), `tool ${await tool()}`)
    await page.keyboard.press('Escape')
  }],
  // Near a shape's edge the select tool shows its four side midpoints; the connector tool
  // over a shape outlines it with its own outline (an ellipse's, not a rectangle) and shows them too.
  ['connect-points', async () => {
    const [shape, oval] = await fresh([RECT, { ...RECT, shapeKind: 'ellipse', frame: { ...RECT.frame, x: 600, y: 300 } }])
    const edge = await screen(300 + 6, 330)
    await page.mouse.move(edge.x - 40, edge.y)
    await page.mouse.move(edge.x, edge.y, { steps: 3 })
    const shown = await until(async () => (await hint())?.element === shape, 20)
    const now = await hint()
    const expected = { north: [380, 300], east: [460, 350], south: [380, 400], west: [300, 350] }
    const placed = now?.points?.every((p) => near(p.x, expected[p.side][0], 0.5) && near(p.y, expected[p.side][1], 0.5))
    step('near a shape\'s edge the select tool shows its four side midpoints', shown && now.mode === 'hover' && now.points.length === 4 && placed && (await kit.locator('[data-testid^="board-connect-point-"]').count()) === 4, JSON.stringify(now))
    const middle = await centre(shape)
    await page.mouse.move(middle.x, middle.y, { steps: 3 })
    step('deep inside the shape they go (the shape is still outlined to move)', await until(async () => (await hint()) == null, 20) && (await board(() => window.kitBoard.hover())) === shape)
    // Pressed and dragged, a midpoint starts a connector from that side.
    const west = await screen(300, 350)
    await page.mouse.move(west.x - 30, west.y, { steps: 2 })
    await page.mouse.move(west.x, west.y, { steps: 2 })
    await until(async () => (await hint())?.side === 'west', 20)
    const before = await h.shown()
    await drag(west, await screen(150, 150))
    const made = await newConnector(before)
    const stored = made ? await storedOne(made) : null
    step('a midpoint dragged out starts a connector from that side', stored?.start?.binding?.target === shape && JSON.stringify(stored?.start?.binding?.anchor) === '[0,0.5]' && stored?.end?.binding == null, JSON.stringify(stored)?.slice(0, 240))
    await page.keyboard.press('Escape')
    await page.keyboard.press('a')
    const ovalAt = await centre(oval)
    await page.mouse.move(ovalAt.x - 20, ovalAt.y - 10, { steps: 3 })
    const target = await until(async () => (await hint())?.element === oval && (await kit.getByTestId('board-connect-target').count()) === 1, 20)
    const tag = await kit.getByTestId('board-connect-target').evaluate((node) => `${node.tagName}:${(node.getAttribute('d') ?? '').includes('A')}`).catch(() => null)
    step('the connector tool over an ellipse outlines it with its own outline and shows its four points', target && tag === 'path:true' && (await kit.locator('[data-testid^="board-connect-point-"]').count()) === 4, `${tag} ${JSON.stringify(await hint())}`)
    await page.keyboard.press('Escape')
    await until(async () => (await tool()) === 'select', 20)
  }],
  // Within 16 px of a side midpoint the end snaps to it.
  ['connect-snap', async () => {
    const [a, b] = await fresh([{ ...RECT, frame: { ...RECT.frame, x: 100, y: 300 } }, { ...RECT, frame: { ...RECT.frame, x: 600, y: 200 } }])
    await page.keyboard.press('a')
    const before = await h.shown()
    // 10 units left of and 7 below B's west midpoint (600, 250): outside B, near the point.
    const held = await holdAndRelease(await centre(a), await screen(590, 257), { settled: async () => (await hint())?.side === 'west' })
    const made = await newConnector(before)
    const stored = made ? await storedOne(made) : null
    step('within 16 px of a side midpoint the end snaps to it', held.hint?.element === b && held.hint?.side === 'west' && stored?.end?.binding?.target === b && JSON.stringify(stored?.end?.binding?.anchor) === '[0,0.5]', `${JSON.stringify(held.hint)} ${JSON.stringify(stored?.end)}`)
    step('the snapped midpoint is marked while the pointer is there', held.draft?.[0]?.end?.target === b && near(held.draft?.[0]?.end?.point?.x, 600, 0.01) && near(held.draft?.[0]?.end?.point?.y, 250, 0.01), JSON.stringify(held.draft?.[0]?.end))
    await page.keyboard.press('Escape')
    // Pressed deep inside a shape that lies over another, near that one's edge: the end is the top shape's.
    const [under, top, far] = await fresh([{ ...RECT, frame: { ...RECT.frame, x: 100, y: 200 } }, { ...RECT, frame: { ...RECT.frame, x: 140, y: 240 } }, { ...RECT, frame: { ...RECT.frame, x: 600, y: 200 } }])
    await page.keyboard.press('a')
    const others = await h.shown()
    await drag(await screen(220, 292), await centre(far))
    const over = await newConnector(others)
    const overStored = over ? await storedOne(over) : null
    step('over a shape, an edge of one under it does not take the end', overStored?.start?.binding?.target === top && overStored?.start?.binding?.target !== under, JSON.stringify(overStored?.start))
    await page.keyboard.press('Escape')
  }],
  // The line being drawn is the engine's connector, with its arrowhead and the target
  // outlined, and it is the route the release commits. A connector from a shape's handle takes the
  // drawing style's route (straight by default), not a forced elbow.
  ['connect-draft', async () => {
    const [a, b] = await fresh([{ ...RECT, frame: { ...RECT.frame, x: 100, y: 300 } }, { ...RECT, shapeKind: 'diamond', frame: { ...RECT.frame, x: 600, y: 120 } }])
    await page.keyboard.press('a')
    const before = await h.shown()
    const held = await holdAndRelease(await centre(a), await centre(b))
    const made = await newConnector(before)
    const committed = made ? await routeOf(made) : null
    const route = held.draft?.[0]
    step('the line being drawn has its arrowhead, and the target is outlined', held.live === 1 && route?.heads?.length === 1 && route.heads[0].kind === 'arrow' && held.target === 1 && held.hint?.element === b, `${held.live} ${JSON.stringify(route?.heads)} ${held.target}`)
    step('the line being drawn is the route the release commits', samePoints(route?.points, committed?.points) && route?.path === committed?.path, `${pts(route?.points)} vs ${pts(committed?.points)}`)
    await page.keyboard.press('Escape')
    await page.keyboard.press('Escape')
    const at = await centre(a)
    await page.mouse.click(at.x, at.y)
    await until(async () => (await kit.getByTestId('board-connect-east').count()) === 1, 20)
    const handle = await testid('board-connect-east')
    const others = await h.shown()
    await drag(handle, await centre(b))
    const fromHandle = await newConnector(others)
    const stored = fromHandle ? await storedOne(fromHandle) : null
    step('a connector from a handle takes the default route, not an elbow', stored != null && (stored.connectorKind ?? 'straight') === 'straight' && stored.end?.binding?.target === b, JSON.stringify(stored)?.slice(0, 240))
  }],
  // From a handle to the empty canvas, a straight dangling end where it was let go.
  ['connect-empty', async () => {
    const [a] = await fresh([{ ...RECT, frame: { ...RECT.frame, x: 200, y: 200 } }])
    const at = await centre(a)
    await page.mouse.click(at.x, at.y)
    await until(async () => (await kit.getByTestId('board-connect-east').count()) === 1, 20)
    const before = await h.shown()
    await drag(await testid('board-connect-east'), await screen(560, 520))
    const made = await newConnector(before)
    const stored = made ? await storedOne(made) : null
    const route = made ? await routeOf(made) : null
    const end = Array.isArray(stored?.end?.point) ? { x: stored.end.point[0], y: stored.end.point[1] } : stored?.end?.point
    step('let go on the empty canvas, the end is free where it was let go', stored?.end?.binding == null && near(end?.x, 560, 1) && near(end?.y, 520, 1) && stored?.start?.binding?.target === a, JSON.stringify(stored)?.slice(0, 240))
    step('and the line is straight, not looping back through the shape', route?.points?.length === 2, pts(route?.points))
  }],
  // An end moved to another shape keeps the label (shown while dragged and after).
  ['rebind-label', async () => {
    const [a, b, c] = await fresh([{ ...RECT, frame: { ...RECT.frame, x: 100, y: 200 } }, { ...RECT, frame: { ...RECT.frame, x: 600, y: 200 } }, { ...RECT, shapeKind: 'ellipse', frame: { ...RECT.frame, x: 600, y: 500 } }])
    const connector = await connectorOf({ start: { element: a }, end: { element: b }, text: 'yes' })
    const on = await screen(380, 250)
    await page.mouse.click(on.x - 60, on.y)
    await until(async () => JSON.stringify(await selection()) === JSON.stringify([connector]))
    await until(async () => (await kit.getByTestId('board-connector-end').count()) === 1, 20)
    const held = await holdAndRelease(await testid('board-connector-end'), await centre(c), { settled: async (now) => now?.[0]?.end?.target === c })
    step('while the end is dragged the label is drawn with the line', held.draft?.[0]?.text != null && held.hint?.element === c, JSON.stringify(held.draft?.[0]?.text))
    const after = await until(async () => (await storedOne(connector))?.end?.binding?.target === c)
    const drawn = await until(async () => board((id) => document.querySelector(`[data-testid="board-elements"] [data-id="${id}"]`)?.textContent?.includes('yes') ?? false, connector), 40)
    step('re-attached to another shape, the connector keeps its label', after && (await storedOne(connector))?.text === 'yes' && drawn, JSON.stringify(await storedOne(connector))?.slice(0, 240))
  }],
  // A selected connector is highlighted along its line (no box); a segment's middle
  // point dragged adds a bend, a double-click on the bend removes it; an elbow's segment moves sideways.
  ['bends', async () => {
    await fresh([])
    const line = await connectorOf({ start: { point: [200, 300] }, end: { point: [600, 300] }, style: { connectorKind: 'straight' } })
    const on = await screen(300, 300)
    await page.mouse.click(on.x, on.y)
    await until(async () => JSON.stringify(await selection()) === JSON.stringify([line]))
    const ready = await until(async () => (await kit.getByTestId('board-connector-mid-0').count()) === 1, 20)
    step('a selected connector is highlighted along its line, not boxed', (await kit.getByTestId('board-connector-highlight').count()) === 1 && (await kit.getByTestId('board-selection-frame').count()) === 0 && ready)
    const middle = await testid('board-connector-mid-0')
    const there = await screen(400, 300)
    step('the middle point is in the middle of the segment', near(middle?.x, there.x, 1.5) && near(middle?.y, there.y, 1.5), `${JSON.stringify(middle)} vs ${JSON.stringify(there)}`)
    await drag(middle, await screen(400, 180))
    const bent = await until(async () => {
      const w = (await storedOne(line))?.waypoints
      return Array.isArray(w) && w.length === 1 && near(w[0][0] ?? w[0].x, 400, 1) && near(w[0][1] ?? w[0].y, 180, 1)
    })
    step('dragging the middle point adds a bend there (connector.setWaypoints)', bent, JSON.stringify((await storedOne(line))?.waypoints))
    await until(async () => (await kit.getByTestId('board-connector-waypoint-0').count()) === 1, 20)
    const bend = await testid('board-connector-waypoint-0')
    await page.mouse.dblclick(bend.x, bend.y)
    const removed = await until(async () => ((await storedOne(line))?.waypoints ?? []).length === 0)
    step('a double-click on the bend removes it', removed && !(await editorOpen()), JSON.stringify((await storedOne(line))?.waypoints))
    await page.keyboard.press('Escape')
    // An elbow's inner segment moves sideways and the route keeps its right angles.
    const [a, b] = await fresh([{ ...RECT, frame: { ...RECT.frame, x: 100, y: 200 } }, { ...RECT, frame: { ...RECT.frame, x: 600, y: 450 } }])
    const elbow = await connectorOf({ start: { element: a, anchor: [1, 0.5] }, end: { element: b, anchor: [0, 0.5] }, style: { connectorKind: 'elbow' } })
    const start = await screen(300, 250)
    await page.mouse.click(start.x, start.y)
    await until(async () => JSON.stringify(await selection()) === JSON.stringify([elbow]))
    await until(async () => (await kit.getByTestId('board-connector-mid-1').count()) === 1, 20)
    const inner = await testid('board-connector-mid-1')
    await drag(inner, { x: inner.x + 60, y: inner.y + 20 })
    const moved = await until(async () => ((await storedOne(elbow))?.waypoints ?? []).length === 2)
    const corners = (await routeOf(elbow))?.points ?? []
    const square = corners.length >= 3 && corners.slice(1).every((p, i) => near(p.x, corners[i].x, 0.01) || near(p.y, corners[i].y, 0.01))
    step("an elbow's middle segment moves sideways and keeps its right angles", moved && square && near(corners[1]?.x, 490, 1), pts(corners))
  }],
  // A connector with both ends free is dragged as a whole.
  ['free-drag', async () => {
    await fresh([])
    const line = await connectorOf({ start: { point: [200, 300] }, end: { point: [500, 400] } })
    const on = await screen(275, 325)
    await page.mouse.click(on.x, on.y)
    await until(async () => JSON.stringify(await selection()) === JSON.stringify([line]))
    await drag(on, { x: on.x + 100, y: on.y - 60 })
    const point = (end) => (Array.isArray(end?.point) ? { x: end.point[0], y: end.point[1] } : end?.point)
    const moved = await until(async () => near(point((await storedOne(line))?.start)?.x, 300, 1))
    const stored = await storedOne(line)
    step('a connector with two free ends is dragged whole', moved && near(point(stored.start).y, 240, 1) && near(point(stored.end).x, 600, 1) && near(point(stored.end).y, 340, 1), JSON.stringify([stored?.start, stored?.end]))
  }],
  // While a shape moves, its connectors are drawn live on the route they have after the drop,
  // with their arrowhead and label.
  ['move-live', async () => {
    const [a, b] = await fresh([{ ...RECT, frame: { ...RECT.frame, x: 100, y: 200 } }, { ...RECT, frame: { ...RECT.frame, x: 600, y: 450 } }])
    const connector = await connectorOf({ start: { element: a, anchor: [1, 0.5] }, end: { element: b, anchor: [0, 0.5] }, style: { connectorKind: 'elbow' }, text: 'next' })
    const grab = await screen(140, 230)
    const held = await holdAndRelease(grab, { x: grab.x + 90, y: grab.y + 150 }, { settled: async (now) => (now?.[0]?.start?.point?.y ?? 0) > 300 })
    const route = held.draft?.find((item) => item.id === connector)
    await until(async () => ((await boxOf(a))?.y0 ?? 0) > 300)
    const committed = await routeOf(connector)
    step('while a shape moves, its connector is drawn on its real route with arrowhead and label', route != null && held.live === 1 && route.heads.length === 1 && route.text != null && route.points.length === 4, `${held.live} ${pts(route?.points)}`)
    step('the live route is the route after the drop', samePoints(route?.points, committed?.points), `${pts(route?.points)} vs ${pts(committed?.points)}`)
  }],
  // A deleted shape leaves its connector, that end free where it was.
  ['delete-shape', async () => {
    const [a, b] = await fresh([{ ...RECT, frame: { ...RECT.frame, x: 100, y: 200 } }, { ...RECT, frame: { ...RECT.frame, x: 600, y: 200 } }])
    const connector = await connectorOf({ start: { element: a }, end: { element: b } })
    const before = await routeOf(connector)
    const at = await centre(b)
    await page.mouse.click(at.x, at.y)
    await until(async () => JSON.stringify(await selection()) === JSON.stringify([b]))
    await page.keyboard.press('Delete')
    await until(async () => !(await h.shown()).includes(b))
    const stored = await storedOne(connector)
    const after = await routeOf(connector)
    step('deleting a shape leaves its connector, that end free where it was', stored != null && stored.end?.binding == null && stored.start?.binding?.target === a && samePoints(after?.points, before?.points, 0.01), `${JSON.stringify(stored)?.slice(0, 200)} ${pts(after?.points)}`)
  }],
  // The arrows go from node to node by the map's direction (right here); nothing moves.
  ['mind-walk', async () => {
    const m = await mindMap()
    await clickNode(m.a)
    const boxA = await boxOf(m.a)
    const walked = []
    for (const [key, to] of [['ArrowRight', m.a1], ['ArrowDown', m.a2], ['ArrowLeft', m.a], ['ArrowDown', m.b], ['ArrowUp', m.a], ['ArrowLeft', m.root], ['ArrowRight', m.b], ['ArrowDown', m.c], ['ArrowDown', m.c]]) {
      await page.keyboard.press(key)
      const ok = await until(async () => JSON.stringify(await selection()) === JSON.stringify([to]), 20)
      walked.push(`${key}:${ok ? 'ok' : `${names(m)[(await selection())[0]] ?? (await selection())[0]} not ${names(m)[to]}`}`)
    }
    step('the arrows go to the parent, the child nearest across and the siblings before and after', walked.every((entry) => entry.endsWith(':ok')), walked.join(' '))
    step('and move nothing (no nudge)', h.sameBox(await boxOf(m.a), boxA, 0.01), `${fmt(await boxOf(m.a))} vs ${fmt(boxA)}`)
  }],
  // Delete takes a node with everything below it and its branches, in one undo step; its parent is selected.
  ['mind-delete', async () => {
    const m = await mindMap()
    await clickNode(m.a)
    const count = (await h.shown()).length
    await page.keyboard.press('Delete')
    const gone = [m.a, m.a1, m.a2, m.ea, m.ea1, m.ea2]
    const deleted = await until(async () => {
      const now = await h.shown()
      return gone.every((id) => !now.includes(id))
    })
    const left = await h.shown()
    const dangling = []
    for (const id of left) {
      const stored = await storedOne(id)
      if (stored?.kind === 'connector' && (stored.start?.binding == null || stored.end?.binding == null)) dangling.push(id)
    }
    step('Delete on a node takes it, everything below it and their branches', deleted && left.length === count - 6 && left.includes(m.b) && left.includes(m.eb), `${left.length} of ${count}`)
    step('and leaves no branch hanging', dangling.length === 0, JSON.stringify(dangling))
    step('its parent is selected after', await until(async () => JSON.stringify(await selection()) === JSON.stringify([m.root]), 20), JSON.stringify(await selection()))
    await page.keyboard.press(`${mod}+z`)
    const back = await until(async () => {
      const now = await h.shown()
      return gone.every((id) => now.includes(id))
    })
    step('one undo brings the whole branch back', back && (await h.shown()).length === count, `${(await h.shown()).length} of ${count}`)
  }],
  // Space folds and unfolds the selected branch; a Space held for a pan does not.
  ['mind-fold', async () => {
    const m = await mindMap()
    await clickNode(m.a)
    await page.keyboard.press('Space')
    const folded = await until(async () => !(await h.shown()).includes(m.a1) && (await storedOne(m.a))?.mindMapCollapsed === true)
    step('Space folds the selected branch', folded, `${JSON.stringify(await storedOne(m.a))?.slice(0, 160)}`)
    await page.keyboard.press('Space')
    const open = await until(async () => (await h.shown()).includes(m.a1))
    step('Space again unfolds it', open && (await storedOne(m.a))?.mindMapCollapsed !== true)
    const v = await board(() => window.kitBoard.viewport())
    const empty = await screen(150, 650)
    await page.keyboard.down('Space')
    await drag(empty, { x: empty.x + 80, y: empty.y - 40 })
    await page.keyboard.up('Space')
    const moved = await board(() => window.kitBoard.viewport())
    await until(async () => false, 4)
    step('a Space held to pan does not fold the branch', !near(moved.x, v.x, 1) && (await h.shown()).includes(m.a1) && (await storedOne(m.a))?.mindMapCollapsed !== true, `view ${JSON.stringify(v)} → ${JSON.stringify(moved)}`)
  }],
  // A node dragged onto another goes under it (with a drop indicator on the target while dragged); one undo puts it back.
  ['mind-drag-parent', async () => {
    const m = await mindMap()
    const held = await holdMind(m.c, await centre(m.c), await centre(m.a1))
    step('dragging a node over another outlines that node as where it goes', held.drop?.kind === 'onto' && held.drop?.parent === m.a1 && held.indicator === 1 && held.kind === 'onto', JSON.stringify(held))
    step('and the node and what is below it follow the pointer', held.follows, JSON.stringify(held))
    // The stored binding changes in the engine first and the canvas shows it a moment later
    // (a run once read the boxes in between), so the drawn place is waited for too.
    const moved = await until(async () => (await storedOne(m.ec))?.start?.binding?.target === m.a1)
    const laidOut = async () => (await boxOf(m.c)).x0 > (await boxOf(m.a1)).x1 + 50
    await until(laidOut)
    const [a1Box, cBox] = [await boxOf(m.a1), await boxOf(m.c)]
    step('let go there, it goes under that node and the map is laid out again', moved && cBox.x0 > a1Box.x1 + 50, `${fmt(a1Box)} ${fmt(cBox)} ${JSON.stringify((await storedOne(m.ec))?.start)}`)
    step('the indicator goes with the drag', (await kit.getByTestId('board-mind-drop').count()) === 0)
    await page.keyboard.press(`${mod}+z`)
    const back = await until(async () => (await storedOne(m.ec))?.start?.binding?.target === m.root)
    await until(async () => near((await boxOf(m.c)).x0, (await boxOf(m.b)).x0, 1))
    const [cBack, bBack] = [await boxOf(m.c), await boxOf(m.b)]
    step('one undo puts it back', back && near(cBack.x0, bBack.x0, 1), `${fmt(cBack)} ${fmt(bBack)}`)
  }],
  // A node dragged between two siblings takes that place among them.
  ['mind-drag-reorder', async () => {
    const m = await mindMap()
    const [aBox, bBox] = [await boxOf(m.a), await boxOf(m.b)]
    const gap = await screen((aBox.x0 + aBox.x1) / 2, (aBox.y1 + bBox.y0) / 2)
    const held = await holdMind(m.c, await centre(m.c), gap)
    step('dragging a node between two siblings shows a line in the gap', held.drop?.kind === 'between' && held.drop?.parent === m.root && held.drop?.index === 1 && held.indicator === 1 && held.kind === 'between', JSON.stringify(held))
    const ordered = await until(async () => {
      const [a, b, c] = [await boxOf(m.a), await boxOf(m.b), await boxOf(m.c)]
      return c.y0 > a.y1 && c.y1 < b.y0
    })
    step('let go there, it takes that place and the map is laid out again', ordered, `${fmt(await boxOf(m.a))} ${fmt(await boxOf(m.c))} ${fmt(await boxOf(m.b))}`)
  }],
  // Let go away from every node and gap, the map stays as it was.
  ['mind-drag-nowhere', async () => {
    const m = await mindMap()
    const before = await boxOf(m.b)
    const far = await screen(260, 650)
    const held = await holdMind(m.b, await centre(m.b), far)
    await until(async () => false, 6)
    step('dragged to the empty canvas there is no drop indicator', held.drop == null && held.indicator === 0, JSON.stringify(held))
    step('let go there, the node goes back to its place', h.sameBox(await boxOf(m.b), before, 0.01) && (await storedOne(m.eb))?.start?.binding?.target === m.root, `${fmt(await boxOf(m.b))} vs ${fmt(before)}`)
  }],
  // A map's root carries the whole map: every node moves with it, the branches stay bound.
  ['mind-root-drag', async () => {
    const m = await mindMap()
    const [root, a1] = [await boxOf(m.root), await boxOf(m.a1)]
    const from = await centre(m.root)
    await drag(from, { x: from.x + 40, y: from.y + 60 })
    const moved = await until(async () => near((await boxOf(m.root)).x0 - root.x0, 40, 2))
    const [r2, a12] = [await boxOf(m.root), await boxOf(m.a1)]
    const shift = { x: r2.x0 - root.x0, y: r2.y0 - root.y0 }
    step('dragging the root moves the whole map with it', moved && near(shift.y, 60, 2) && near(a12.x0 - a1.x0, shift.x, 0.5) && near(a12.y0 - a1.y0, shift.y, 0.5), `root ${JSON.stringify(shift)} A1 ${fmt(a1)} → ${fmt(a12)}`)
    step('and its branches stay bound', (await storedOne(m.ea1))?.start?.binding?.target === m.a && (await storedOne(m.ea))?.start?.binding?.target === m.root)
  }],
  // A branch is not selected by a click and has no handles.
  ['mind-branch', async () => {
    const m = await mindMap()
    const route = await routeOf(m.eb)
    const p = route.points[Math.floor(route.points.length / 2)] ?? route.points[0]
    const mid = route.points.length > 1 ? { x: (route.points[0].x + route.points[route.points.length - 1].x) / 2, y: (route.points[0].y + route.points[route.points.length - 1].y) / 2 } : p
    const at = await screen(mid.x, mid.y)
    await page.mouse.move(at.x, at.y)
    await page.mouse.move(at.x + 1, at.y)
    const hovered = await board(() => window.kitBoard.hover())
    await page.mouse.click(at.x + 1, at.y)
    await until(async () => false, 4)
    step('a branch is not hovered or selected by a click', hovered !== m.eb && !(await selection()).includes(m.eb), `hover ${hovered} selection ${JSON.stringify(await selection())} at ${JSON.stringify(mid)} ${pts(route.points)}`)
    step('and shows no ends or bends', (await kit.getByTestId('board-connector-end').count()) === 0 && (await kit.getByTestId('board-connector-mid-0').count()) === 0)
  }],
  // The line drawn is the stroke's own colour, width and opacity, and the stroke drawn after is the same.
  ['pen-look', async () => {
    await fresh([])
    await page.keyboard.press('p')
    await until(async () => (await tool()) === 'pen', 20)
    await press('board-style-strokeColor-red')
    await press('board-style-strokeSize-large')
    await until(async () => (await kit.getByTestId('board-style-strokeSize-large').getAttribute('aria-pressed')) === 'true', 20)
    await kit.getByTestId('board-canvas').focus()
    const before = await h.shown()
    const from = await screen(200, 300)
    await page.mouse.move(from.x, from.y)
    await page.mouse.down()
    for (let i = 1; i <= 12; i += 1) await page.mouse.move(from.x + i * 20, from.y + Math.sin(i / 2) * 30)
    let drawing = null
    await until(async () => (drawing = await board(() => window.kitBoard.penDraft())) != null && drawing.points.length > 5, 20)
    const drawnWidth = await board(() => {
      const line = document.querySelector('[data-testid="board-pen-draft"]')
      return line ? { width: Number(line.getAttribute('stroke-width')), effect: getComputedStyle(line).vectorEffect, stroke: line.style.stroke } : null
    })
    await page.mouse.up()
    let made = null
    await until(async () => (made = (await h.shown()).find((id) => !before.includes(id)) ?? null) != null)
    const engine = made
      ? await board((id) => {
          const path = [...document.querySelectorAll(`[data-testid="board-elements"] [data-id="${id}"] path`)].find((node) => !node.classList.contains('kb-hit'))
          return path ? { width: Number(path.getAttribute('stroke-width')), stroke: path.getAttribute('stroke') } : null
        }, made)
      : null
    step('the line while drawing is as wide on the board as the stroke it makes', drawing?.width === 4 && engine?.width === 4 && drawnWidth?.width === 4 && drawnWidth.effect !== 'non-scaling-stroke', `${JSON.stringify(drawing && { ...drawing, points: drawing.points.length })} ${JSON.stringify(drawnWidth)} engine ${JSON.stringify(engine)}`)
    step('and has its colour', drawing?.color?.includes('--kb-stroke-red') && engine?.stroke?.includes('--kb-stroke-red'), `${drawing?.color} vs ${engine?.stroke}`)
    await press('board-style-strokeColor-ink')
    await press('board-style-strokeSize-medium')
    await page.keyboard.press('Escape')
  }],
  // A click with the pen leaves a dot.
  ['pen-dot', async () => {
    await fresh([])
    await page.keyboard.press('p')
    await until(async () => (await tool()) === 'pen', 20)
    const at = await screen(300, 300)
    await page.mouse.click(at.x, at.y)
    let made = null
    await until(async () => (made = (await h.shown())[0] ?? null) != null)
    const stored = made ? await storedOne(made) : null
    const points = (stored?.points ?? []).map((q) => (Array.isArray(q) ? { x: q[0], y: q[1] } : q))
    const span = points.length === 2 ? Math.hypot(points[1].x - points[0].x, points[1].y - points[0].y) : null
    step('a click with the pen leaves a dot where it was clicked', stored?.kind === 'stroke' && span != null && span < 1 && near(points[0].x, 300, 2) && near(points[0].y, 300, 2), JSON.stringify(stored)?.slice(0, 200))
    const dot = made
      ? await board((id) => {
          const path = [...document.querySelectorAll(`[data-testid="board-elements"] [data-id="${id}"] path`)].find((node) => !node.classList.contains('kb-hit'))
          return path ? { cap: path.getAttribute('stroke-linecap'), width: Number(path.getAttribute('stroke-width')), d: path.getAttribute('d') } : null
        }, made)
      : null
    step('and it is drawn as a dot (a hair-long line with round ends as wide as the line)', dot?.cap === 'round' && dot.width >= 1, JSON.stringify(dot))
    await page.keyboard.press('Escape')
  }],
  // The eraser is a round cursor; what it touches fades and goes on release, in one undo step.
  ['eraser-look', async () => {
    const [first, second] = await fresh([
      { kind: 'stroke', points: [[200, 250], [500, 250]] },
      { kind: 'stroke', points: [[200, 400], [500, 400]] },
    ])
    await page.keyboard.press('e')
    await until(async () => (await tool()) === 'eraser', 20)
    const hover = await screen(150, 320)
    await page.mouse.move(hover.x, hover.y)
    await page.mouse.move(hover.x + 2, hover.y)
    const ring = await board(() => {
      const node = document.querySelector('[data-testid="board-eraser-ring"]')
      const b = node?.getBoundingClientRect()
      return node ? { visible: node.getAttribute('visibility') !== 'hidden', w: b.width, cursor: getComputedStyle(document.querySelector('[data-testid="board-canvas"]')).cursor } : null
    })
    step('the eraser is a round cursor', ring?.visible && ring.w > 10 && ring.w < 24 && ring.cursor === 'none', JSON.stringify(ring))
    const from = await screen(350, 200)
    await page.mouse.move(from.x, from.y)
    await page.mouse.down()
    for (let i = 1; i <= 10; i += 1) await page.mouse.move(from.x, from.y + i * 10)
    const faded = await until(async () => board((id) => document.querySelector(`[data-testid="board-elements"] [data-id="${id}"]`)?.classList.contains('board-faded') ?? false, first), 20)
    const other = await board((id) => document.querySelector(`[data-testid="board-elements"] [data-id="${id}"]`)?.classList.contains('board-faded') ?? null, second)
    step('what it touches fades, still drawn, until the release', faded && (await h.shown()).includes(first) && other === false, `faded ${faded} other ${other} trace ${JSON.stringify(await board(() => window.kitBoard.trace()))}`)
    await page.mouse.up()
    const gone = await until(async () => !(await h.shown()).includes(first))
    step('on release it is deleted, the rest stays', gone && (await h.shown()).includes(second))
    await page.keyboard.press(`${mod}+z`)
    const back = await until(async () => (await h.shown()).includes(first))
    const plain = await board((id) => document.querySelector(`[data-testid="board-elements"] [data-id="${id}"]`)?.classList.contains('board-faded') ?? null, first)
    step('one undo brings it back, not faded', back && plain === false, `${back} ${plain}`)
    await page.keyboard.press('Escape')
  }],
  // Tidy up from the bar's Align menu; one Undo.
  ['tidy-bar', async () => {
    const { ids, links } = await heap()
    const before = await Promise.all(ids.map(boxOf))
    await drag(await screen(200, 120), await screen(640, 460))
    const all = await until(async () => {
      const picked = await selection()
      return ids.every((id) => picked.includes(id))
    })
    const shown = await until(async () => (await barCount()) === 1, 40)
    await press('board-bar-align')
    const offered = await until(async () => (await kit.getByTestId('board-bar-tidy').count()) === 1, 20)
    await press('board-bar-tidy')
    let boxes = []
    const apart = await until(async () => {
      boxes = await Promise.all(ids.map(boxOf))
      return boxes.every(Boolean) && overlaps(boxes).length === 0
    })
    step('several selected, Tidy up from the bar lays them out: no shape overlaps another', all && shown && offered && apart, `selection ${JSON.stringify(await selection())} boxes ${boxes.map(fmt).join(' ')} overlaps ${JSON.stringify(overlaps(boxes))}`)
    let crossed = []
    const clear = await until(async () => (crossed = await crossing(ids, links)).length === 0, 40)
    step('and no connector is drawn through a shape it does not join', clear, JSON.stringify(crossed))
    step('the keys are the canvas\'s again after the choice', await until(async () => (await focused()) === 'board-canvas', 20), `${await focused()}`)
    await page.keyboard.press(`${mod}+z`)
    let now = []
    const back = await until(async () => {
      now = await Promise.all(ids.map(boxOf))
      return now.every((box, at) => h.sameBox(box, before[at], 0.5))
    })
    step('one Undo puts the heap back', back, `${now.map(fmt).join(' ')} vs ${before.map(fmt).join(' ')}`)
    await page.keyboard.press('Escape')
  }],
  // Arrange › Tidy up with nothing selected: the page's connected shapes; a lone shape stays.
  ['tidy-menu', async () => {
    const { ids } = await heap()
    const pageId = await h.personPage()
    const lone = (await ai([{ command: 'element.add', params: { page: pageId, elements: [{ kind: 'shape', frame: { x: 900, y: 600, width: 100, height: 60 }, text: 'Lone' }] } }])).completed[0].result.ids[0]
    await until(async () => (await h.shown()).includes(lone))
    const loneBefore = await boxOf(lone)
    await kit.getByTestId('board-canvas').focus()
    await page.keyboard.press('Escape')
    await until(async () => (await selection()).length === 0)
    await kit.getByTestId('ribbon-tab-Arrange').click()
    const row = kit.getByTestId('board-cmd-layout.apply')
    const listed = await until(async () => (await row.count()) === 1, 40)
    if (listed) await row.click()
    let boxes = []
    const apart = await until(async () => {
      boxes = await Promise.all(ids.map(boxOf))
      return boxes.every(Boolean) && overlaps(boxes).length === 0
    })
    await kit.getByTestId('ribbon-tab-Edit').click()
    step('Arrange › Tidy up with nothing selected lays out the page\'s connected shapes', listed && apart, `row ${listed} boxes ${boxes.map(fmt).join(' ')}`)
    step('and leaves a shape joined to nothing where it was', h.sameBox(await boxOf(lone), loneBefore, 0.01), `${fmt(await boxOf(lone))} vs ${fmt(loneBefore)}`)
  }],
  // Insert › From text…, the outline example, an error with its line, Cmd/Ctrl+Enter, one Undo.
  ['ttd-outline', async () => {
    await fresh([])
    await board(() => window.kitBoard.setViewport({ x: -200, y: -100, zoom: 1 }))
    const opened = await openFromText()
    let seen = await ttd()
    const previewed = await until(async () => {
      seen = await ttd()
      return seen.state === 'shown' && seen.svg && seen.insert === true
    })
    step('Insert › From text… opens the dialog with the outline example, previewed, Insert ready', opened && previewed && /^# /.test(seen.text ?? '') && /\d/.test(seen.counts), JSON.stringify(seen))
    const lines = (seen.text ?? '').split('\n').length
    await typeAtEnd('Just words')
    const broken = await until(async () => {
      seen = await ttd()
      return seen.state === 'error'
    })
    step('a line the outline does not understand shows its line number over the dimmed preview', broken && seen.line === String(lines) && seen.error?.includes(`line ${lines}`) && seen.dimmed === true && seen.svg, JSON.stringify(seen))
    step('and Insert waits', seen.insert === false, JSON.stringify(seen))
    for (let i = 0; i < 'Just words'.length; i += 1) await page.keyboard.press('Backspace')
    const fixed = await until(async () => {
      seen = await ttd()
      return seen.state === 'shown' && seen.insert === true
    })
    step('fixed, the preview is whole again and Insert ready', fixed && seen.dimmed === false && seen.error == null, JSON.stringify(seen))
    const before = await h.shown()
    await page.keyboard.press(`${mod}+Enter`)
    const closed = await until(async () => !(await ttd()).open)
    let picked = []
    const inserted = await until(async () => (picked = await selection()).length === 10 && (await h.shown()).length === before.length + 19)
    const middle = await viewMiddle()
    const placed = await around(picked)
    const centred = placed != null && near((placed.x0 + placed.x1) / 2, middle.x, 2) && near((placed.y0 + placed.y1) / 2, middle.y, 2)
    step(`${mod}+Enter inserts the mind map at the centre of the view, its nodes selected`, closed && inserted && centred, `closed ${closed} selection ${picked.length} shown ${(await h.shown()).length - before.length} box ${fmt(placed)} middle ${JSON.stringify(middle)}`)
    step('the keys are the canvas\'s again', await until(async () => (await focused()) === 'board-canvas', 20), `${await focused()}`)
    await page.keyboard.press(`${mod}+z`)
    const undone = await until(async () => (await h.shown()).length === before.length)
    step('one Undo takes the whole mind map away', undone, `${(await h.shown()).length} vs ${before.length}`)
  }],
  // The Mermaid example with a subgraph, a `click` line refused with its line, the Insert button
  // (a `style` line is left out: `ttd-styling`).
  ['ttd-mermaid', async () => {
    await fresh([])
    const opened = await openFromText()
    await press('board-ttd-format-mermaid')
    let seen = await ttd()
    const previewed = await until(async () => {
      seen = await ttd()
      return (seen.text ?? '').startsWith('flowchart') && seen.state === 'shown' && seen.insert === true && /\bframe\b|画框/.test(seen.counts)
    })
    step('the Mermaid example is previewed (a frame among its counts)', opened && previewed, JSON.stringify(seen))
    const lines = (seen.text ?? '').split('\n').length
    await typeAtEnd('click start callback')
    const broken = await until(async () => {
      seen = await ttd()
      return seen.state === 'error'
    })
    step('a `click` line is refused with its line number, the preview dimmed, Insert waiting', broken && seen.line === String(lines) && seen.error?.includes('click') && seen.dimmed === true && seen.insert === false, JSON.stringify(seen))
    for (let i = 0; i < 'click start callback'.length; i += 1) await page.keyboard.press('Backspace')
    await until(async () => {
      seen = await ttd()
      return seen.state === 'shown' && seen.insert === true
    })
    const before = await h.shown()
    const pressed = await press('board-ttd-insert')
    const closed = await until(async () => !(await ttd()).open)
    let picked = []
    const inserted = await until(async () => (picked = await selection()).length > 0 && (await h.shown()).length > before.length)
    const kinds = await Promise.all(picked.map(async (id) => (await storedOne(id))?.kind))
    step('Insert places the flow chart, its frame among what is selected', pressed && closed && inserted && kinds.includes('frame'), `${JSON.stringify(kinds)}`)
    step('the keys are the canvas\'s again', await until(async () => (await focused()) === 'board-canvas', 20), `${await focused()}`)
    await page.keyboard.press(`${mod}+z`)
    const undone = await until(async () => (await h.shown()).length === before.length)
    step('one Undo takes the whole flow chart away', undone, `${(await h.shown()).length} vs ${before.length}`)
  }],
  // The link card's dialog starts with "https://"; an address typed or pasted
  // whole after it is kept once, not as "https://https://…".
  ['link-url', async () => {
    await fresh([])
    await kit.locator('.kui-tool-rail [data-testid="board-tool-card"]').click({ button: 'right' })
    await kit.locator('.kui-tool-flyout [data-testid="board-tool-link"]').click()
    const shown = await until(async () => (await kit.getByTestId('board-link-dialog').count()) === 1, 40)
    const before = await h.shown()
    await page.keyboard.type('https://example.com/plan')
    await page.keyboard.press('Enter')
    let made = null
    await until(async () => (made = (await h.shown()).find((id) => !before.includes(id)) ?? null) != null, 40)
    const card = made ? (await storedOne(made))?.card : null
    step('an address typed whole after the dialog\'s "https://" is kept once', shown && card?.kind === 'link' && card.url === 'https://example.com/plan', JSON.stringify(card))
    step('and the keys are the canvas\'s again', await until(async () => (await focused()) === 'board-canvas', 20), `${await focused()}`)
    await page.keyboard.press('Escape')
  }],
  // The eraser takes the pen's and the highlighter's strokes
  // only; a shape, a group's members and a connector it passes stay and do not fade. Before, it
  // deleted whatever it passed.
  ['eraser-ink-only', async () => {
    const [shape, ink, mark, left, right] = await fresh([
      { kind: 'shape', frame: { x: 200, y: 200, width: 160, height: 100 }, text: 'Keep' },
      { kind: 'stroke', points: [[150, 400], [650, 400]] },
      { kind: 'stroke', points: [[150, 250], [650, 250]], strokeColor: { preset: 'yellow' }, opacity: 0.45 },
      { kind: 'shape', frame: { x: 450, y: 200, width: 100, height: 100 } },
      { kind: 'shape', frame: { x: 450, y: 460, width: 100, height: 60 } },
    ])
    const grouped = await ai([{ command: 'arrange.group', params: { ids: [left, right] } }])
    const group = grouped.completed[0].result.id
    const line = await connectorOf({ start: { point: [150, 350] }, end: { point: [650, 350] } })
    const kept = [shape, left, right, line]
    await kit.getByTestId('board-canvas').focus()
    await page.keyboard.press('e')
    await until(async () => (await tool()) === 'eraser', 20)
    const fadedNow = () => board(() => [...document.querySelectorAll('[data-testid="board-elements"] .board-faded')].map((node) => node.getAttribute('data-id')))
    // Down through the shape at x 280, across below everything, up through the group at x 500.
    const path = []
    for (let y = 170; y <= 540; y += 10) path.push([280, y])
    for (let x = 290; x <= 500; x += 10) path.push([x, 540])
    for (let y = 530; y >= 170; y -= 10) path.push([500, y])
    const first = await screen(...path[0])
    await page.mouse.move(first.x, first.y)
    await page.mouse.down()
    for (const point of path.slice(1)) {
      const at = await screen(...point)
      await page.mouse.move(at.x, at.y)
    }
    const during = await fadedNow()
    await page.mouse.up()
    step('passing over strokes and other elements, only the strokes fade', during.includes(ink) && during.includes(mark) && kept.every((id) => !during.includes(id)), JSON.stringify(during))
    const gone = await until(async () => !(await h.shown()).includes(ink) && !(await h.shown()).includes(mark))
    const shownNow = await h.shown()
    step('on release the strokes are deleted; the shape, the group and the connector stay', gone && kept.every((id) => shownNow.includes(id)) && (await board((id) => window.kitBoard.parent(id), left)) === group, JSON.stringify(shownNow))
    await page.keyboard.press(`${mod}+z`)
    step('one undo brings both strokes back', await until(async () => (await h.shown()).includes(ink) && (await h.shown()).includes(mark)))
    await page.keyboard.press('Escape')
  }],
  // ClassDef, style, linkStyle, class lines and :::
  // classes are left out, and the dialog says on how many lines, under the preview; a click line is
  // still refused with its line number. Before, the first styling line was refused.
  ['ttd-styling', async () => {
    await fresh([])
    const opened = await openFromText()
    await press('board-ttd-format-mermaid')
    let seen = await ttd()
    await until(async () => {
      seen = await ttd()
      return (seen.text ?? '').startsWith('flowchart') && seen.state === 'shown' && seen.insert === true
    })
    const ignoredNote = () => board(() => document.querySelector('[data-testid="board-ttd-ignored"]')?.textContent ?? null)
    step('the Mermaid example leaves nothing out', opened && (await ignoredNote()) == null, JSON.stringify(seen))
    const lines = (seen.text ?? '').split('\n').length
    const styling = '  classDef hot fill:#f96\n  style start fill:#f9f\n  idea:::hot\n'
    await typeAtEnd(styling)
    let note = null
    const read = await until(async () => {
      seen = await ttd()
      note = await ignoredNote()
      return seen.state === 'shown' && seen.insert === true && note != null
    })
    step('styling lines are left out, not refused, and counted under the preview', read && seen.error == null && note === 'Styling ignored on 3 lines', `${JSON.stringify(seen)} ${JSON.stringify(note)}`)
    await typeAtEnd('  click idea callback')
    const refused = await until(async () => {
      seen = await ttd()
      return seen.state === 'error'
    })
    step('a click line is still refused with its line number', refused && seen.line === String(lines + 3) && seen.error?.includes('click') && seen.insert === false, JSON.stringify(seen))
    for (let i = 0; i < '  click idea callback'.length; i += 1) await page.keyboard.press('Backspace')
    await until(async () => {
      seen = await ttd()
      return seen.state === 'shown' && seen.insert === true
    })
    const before = await h.shown()
    await press('board-ttd-insert')
    const inserted = await until(async () => !(await ttd()).open && (await h.shown()).length > before.length)
    const made = (await h.shown()).filter((id) => !before.includes(id))
    const texts = await Promise.all(made.map(async (id) => (await storedOne(id))?.text ?? ''))
    step('Insert makes the chart without the styling', inserted && texts.includes('Write the idea down') && !texts.some((text) => /classDef|fill:|:::/.test(text)), JSON.stringify(texts))
    await page.keyboard.press(`${mod}+z`)
    await until(async () => (await h.shown()).length === before.length)
    // In Chinese.
    const zh = await page.context().newPage()
    try {
      const url = new URL(page.url())
      url.searchParams.set('locale', 'zh-CN')
      await zh.goto(url.href)
      await zh.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
      const app = zh.frameLocator('#kit')
      await app.getByTestId('board-canvas').waitFor()
      await app.getByTestId('ribbon-tab-Insert').click()
      await app.getByTestId('board-control-diagram.fromText').click()
      await app.getByTestId('board-ttd-format-mermaid').click()
      const frame = await (await zh.$('#kit')).contentFrame()
      await frame.waitForFunction(() => document.querySelector('[data-testid="board-ttd-source"]')?.value?.startsWith('flowchart'))
      await frame.evaluate(() => {
        const area = document.querySelector('[data-testid="board-ttd-source"]')
        area.focus()
        area.setSelectionRange(area.value.length, area.value.length)
      })
      await zh.keyboard.type('  style start fill:#f9f\n')
      let zhNote = null
      await frame.waitForFunction(() => document.querySelector('[data-testid="board-ttd-ignored"]') != null, null, { timeout: 10000 }).catch(() => undefined)
      zhNote = await frame.evaluate(() => document.querySelector('[data-testid="board-ttd-ignored"]')?.textContent ?? null)
      step('in Chinese the note reads in Chinese', zhNote === '忽略了 1 行里的样式', JSON.stringify(zhNote))
    } finally {
      await zh.close()
    }
  }],
  // A selected connector's segment middle point is not drawn over its label; it
  // sits beside the label on the segment, and dragged it still adds a bend. Before, it covered the label.
  ['mid-off-label', async () => {
    await fresh([])
    const line = await connectorOf({ start: { point: [200, 300] }, end: { point: [600, 300] }, style: { connectorKind: 'straight' }, text: 'yes' })
    await until(async () => board((id) => document.querySelector(`[data-testid="board-elements"] [data-id="${id}"]`)?.textContent?.includes('yes') ?? false, line))
    const on = await screen(250, 300)
    await page.mouse.click(on.x, on.y)
    await until(async () => JSON.stringify(await selection()) === JSON.stringify([line]))
    const shown = await until(async () => (await kit.getByTestId('board-connector-mid-0').count()) === 1, 20)
    const rects = await board((id) => {
      const box = (node) => {
        const r = node?.getBoundingClientRect()
        return r ? { x0: r.left, y0: r.top, x1: r.right, y1: r.bottom } : null
      }
      return { label: box(document.querySelector(`[data-testid="board-elements"] [data-id="${id}"] text`)), handle: box(document.querySelector('[data-testid="board-connector-mid-0"]')) }
    }, line)
    const frameAt = await (await page.$('#kit')).boundingBox()
    const handleAt = rects.handle ? { x: frameAt.x + (rects.handle.x0 + rects.handle.x1) / 2, y: frameAt.y + (rects.handle.y0 + rects.handle.y1) / 2 } : null
    const onLine = handleAt && near(handleAt.y, (await screen(400, 300)).y, 1.5) && handleAt.x > (await screen(200, 300)).x && handleAt.x < (await screen(600, 300)).x
    step("the segment's middle point keeps off the label, on the segment", shown && rects.label && rects.handle && !intersects(rects.label, rects.handle) && onLine, `${JSON.stringify(rects)} ${JSON.stringify(handleAt)}`)
    await drag(handleAt, { x: handleAt.x, y: handleAt.y - 120 })
    const bent = await until(async () => ((await storedOne(line))?.waypoints ?? []).length === 1)
    step('dragged from there it still adds a bend', bent, JSON.stringify((await storedOne(line))?.waypoints))
    await page.keyboard.press('Escape')
  }],
  // A mind-map node being dragged is drawn over the other nodes (here B over C,
  // which the page draws after it); Escape puts the page's order back. Before, C covered it.
  ['mind-drag-top', async () => {
    const m = await mindMap()
    const order = () => board(() => [...document.querySelectorAll('[data-testid="board-elements"] [data-id]')].map((node) => node.getAttribute('data-id')))
    const from = await centre(m.b)
    const to = await centre(m.c)
    const before = await order()
    await page.mouse.move(from.x, from.y)
    await page.mouse.down()
    for (let i = 1; i <= 10; i += 1) await page.mouse.move(from.x + ((to.x - from.x) * i) / 10, from.y + ((to.y - from.y) * i) / 10)
    await until(async () => (await board(() => window.kitBoard.gesture()))?.phase === 'dragging', 20)
    const during = await order()
    await page.keyboard.press('Escape')
    await page.mouse.up()
    const after = await until(async () => {
      const now = await order()
      return now.indexOf(m.b) < now.indexOf(m.c)
    }, 20)
    step('the page draws C over B before the drag', before.indexOf(m.b) < before.indexOf(m.c), JSON.stringify(before))
    step('while B is dragged it is drawn over C', during.indexOf(m.b) > during.indexOf(m.c), JSON.stringify(during))
    step('cancelled, the page order is back', after, JSON.stringify(await order()))
  }],
  // A diagram from text goes into free space nearest the middle of the view, not
  // over what is there, and the view shows it whole. Before, it was centred on the view, covering it.
  ['ttd-free-space', async () => {
    const [block] = await fresh([{ kind: 'shape', frame: { x: 300, y: 150, width: 700, height: 500 }, text: 'Already here' }])
    const middle = await viewMiddle()
    const blockBox = await boxOf(block)
    const covered = middle.x > blockBox.x0 && middle.x < blockBox.x1 && middle.y > blockBox.y0 && middle.y < blockBox.y1
    const opened = await openFromText()
    await press('board-ttd-format-mermaid')
    await until(async () => {
      const seen = await ttd()
      return (seen.text ?? '').startsWith('flowchart') && seen.state === 'shown' && seen.insert === true
    })
    const before = await h.shown()
    await press('board-ttd-insert')
    let made = []
    await until(async () => !(await ttd()).open && (made = (await h.shown()).filter((id) => !before.includes(id))).length > 0)
    await until(async () => false, 4)
    const placed = await around(made)
    const v = await board(() => window.kitBoard.viewport())
    const svg = await h.svgBox()
    const seen = { x0: v.x, y0: v.y, x1: v.x + svg.width / v.zoom, y1: v.y + svg.height / v.zoom }
    step('the shape covers the middle of the view', covered, `${JSON.stringify(middle)} ${fmt(blockBox)}`)
    step('the diagram from text goes beside it, not over it', opened && placed != null && !intersects(placed, blockBox), `${fmt(placed)} vs ${fmt(blockBox)}`)
    step('and the view shows it whole', placed != null && placed.x0 >= seen.x0 - 0.5 && placed.y0 >= seen.y0 - 0.5 && placed.x1 <= seen.x1 + 0.5 && placed.y1 <= seen.y1 + 0.5, `${fmt(placed)} in ${fmt(seen)}`)
    await page.keyboard.press(`${mod}+z`)
    await until(async () => (await h.shown()).length === before.length)
  }],
  // Opened in zh-CN, the menus and their commands read in Chinese, as the rest of the editor does.
  ['menus-zh', async () => {
    const zh = await page.context().newPage()
    try {
      const url = new URL(page.url())
      url.searchParams.set('locale', 'zh-CN')
      await zh.goto(url.href)
      await zh.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
      const app = zh.frameLocator('#kit')
      await app.getByTestId('board-canvas').waitFor()
      const tabs = await Promise.all(['Edit', 'Insert', 'Arrange', 'Page', 'View'].map((tab) => app.getByTestId(`ribbon-tab-${tab}`).textContent()))
      step('the menus read in Chinese', JSON.stringify(tabs) === JSON.stringify(['编辑', '插入', '排列', '页面', '视图']), JSON.stringify(tabs))
      const rows = []
      for (const tab of ['Edit', 'Insert', 'Arrange', 'Page', 'View']) {
        await app.getByTestId(`ribbon-tab-${tab}`).click()
        const items = app.locator('[data-testid^="board-cmd-"], [data-testid^="board-control-"]')
        await items.first().waitFor()
        for (const text of await items.allTextContents()) rows.push(text.trim())
      }
      const english = rows.filter((text) => /[A-Za-z]{3,}/.test(text) && !/Mermaid/.test(text))
      step('and so do their commands', rows.length >= 20 && english.length === 0, JSON.stringify(english))
    } finally {
      await zh.close()
    }
  }],
  // Insert lists the rail's tools in the rail's order, then From text… and From preset…; each
  // tool row picks the rail's tool (before, Card and Picture failed with "give exactly one of file
  // and url" and Frame and Connector asked for their parameters as JSON); Card places a card for a
  // picked file; From preset… opens the gallery; Page › Rename page and the other page commands
  // start on the page shown.
  ['menu-rows', async () => {
    await fresh([])
    const toastText = () => board(() => [...document.querySelectorAll('.kui-toast, [role="alert"], [role="status"]')].map((node) => node.textContent ?? '').join(' | '))
    const row = async (tab, testId) => {
      await kit.getByTestId(`ribbon-tab-${tab}`).click()
      await kit.getByTestId(testId).click()
    }
    await kit.getByTestId('ribbon-tab-Insert').click()
    const listed = await kit.locator('[data-testid^="board-cmd-"], [data-testid^="board-control-"]').evaluateAll((nodes) => nodes.map((node) => node.getAttribute('data-testid')))
    const insertRows = ['tool.shape', 'tool.note', 'tool.mindmap', 'tool.text', 'tool.connector', 'tool.pen', 'tool.highlight', 'tool.frame', 'image.insert', 'card.add', 'tool.link', 'diagram.fromText', 'preset.open'].map((id) => (id.startsWith('cmd-') ? `board-${id}` : `board-control-${id}`))
    step("Insert lists the rail's tools in the rail's order, then From text… and From preset…", JSON.stringify(listed) === JSON.stringify(insertRows), JSON.stringify(listed))
    step('Insert has no row asking for Frame\'s or Connector\'s parameters', !listed.includes('board-cmd-frame.add') && !listed.includes('board-cmd-connector.add'))
    for (const [id, picked] of [['tool.shape', 'shape'], ['tool.note', 'note'], ['tool.mindmap', 'mindmap'], ['tool.text', 'text'], ['tool.connector', 'connector'], ['tool.pen', 'pen'], ['tool.highlight', 'highlight'], ['tool.frame', 'frame']]) {
      await row('Insert', `board-control-${id}`)
      step(`Insert › ${id.slice('tool.'.length)} picks the ${picked} tool, no dialog`, (await until(async () => (await tool()) === picked, 20)) && (await kit.locator('.kui-dialog').count()) === 0, `${await tool()}`)
      await page.keyboard.press('Escape')
    }
    await page.evaluate(() => window.devHost.files.set('Notes/Plan.md', { bytes: new TextEncoder().encode('# Plan').buffer, version: 1 }))
    const before = await h.shown()
    await row('Insert', 'board-control-card.add')
    let made = null
    await until(async () => (made = (await h.shown()).find((id) => !before.includes(id)) ?? null) != null, 60)
    const card = made ? await storedOne(made) : null
    step('Insert › Card places a card for a picked file, as the rail\'s card tool does', card?.kind === 'card' && card.card?.target?.path === 'Notes/Plan.md' && !/failed/i.test(await toastText()), `${JSON.stringify(card?.card)} ${await toastText()}`)
    await page.evaluate(() => window.devHost.files.delete('Notes/Plan.md'))
    await page.keyboard.press('Escape')
    await row('Insert', 'board-control-preset.open')
    step('Insert › From preset… opens the preset gallery', await until(async () => (await kit.getByTestId('board-presets').count()) === 1, 20))
    await page.keyboard.press('Escape')
    await until(async () => (await kit.getByTestId('board-presets').count()) === 0, 20)
    await row('Page', 'board-cmd-page.rename')
    const dialog = kit.locator('.kui-dialog')
    await until(async () => (await dialog.count()) === 1, 20)
    const fields = await dialog.locator('input').evaluateAll((inputs) => inputs.map((input) => input.value))
    const shown = await h.personPage()
    step('Page › Rename page starts on the page shown', fields.includes(shown), `${JSON.stringify(fields)} vs ${shown}`)
    await page.keyboard.press('Escape')
    await kit.getByTestId('ribbon-tab-Edit').click()
  }],
  // The top bar's right end is the frame's own (save state, Ask Agent, ⋯): the board puts no buttons
  // there; Presets are in Insert › From preset… and the keyboard shortcuts in ⋯.
  ['top-bar', async () => {
    const end = kit.locator('[data-testid="board-top-bar"] .kui-ribbon-end')
    const buttons = await end.locator('button').evaluateAll((nodes) => nodes.map((node) => ({ id: node.getAttribute('data-testid'), ui: node.getAttribute('data-kit-ui-id') })))
    const own = buttons.filter((button) => (button.ui ?? '').startsWith('control:') || /^board-(presets|shortcuts)-open$/.test(button.id ?? ''))
    step('the top bar holds no button of the board\'s own (no Presets, no Keyboard shortcuts)', buttons.length > 0 && own.length === 0, JSON.stringify(buttons))
    step('and ends with the frame\'s More button', buttons.at(-1)?.id === 'board-more', JSON.stringify(buttons.at(-1)))
    step('the Presets control is gone everywhere', (await kit.locator('[data-kit-ui-id="control:presets"], [data-testid="board-presets-open"]').count()) === 0)
  }],
  // Edit: Undo, Redo | Cut, Copy, Paste | Duplicate, Delete | Select all; each row works.
  ['edit-rows', async () => {
    const ids = await fresh([RECT, { ...RECT, frame: { ...RECT.frame, x: 600, y: 300 } }])
    const row = async (testId) => {
      await kit.getByTestId('ribbon-tab-Edit').click()
      await kit.getByTestId(testId).click()
    }
    await kit.getByTestId('ribbon-tab-Edit').click()
    const listed = await kit.locator('[data-testid^="board-cmd-"], [data-testid^="board-control-"]').evaluateAll((nodes) => nodes.map((node) => node.getAttribute('data-testid')))
    const expected = ['cmd-edit.undo', 'cmd-edit.redo', 'control-edit.cut', 'control-edit.copy', 'control-edit.paste', 'cmd-edit.duplicate', 'cmd-edit.delete', 'control-edit.selectAll'].map((id) => `board-${id}`)
    step('Edit lists Cut, Copy, Paste, Duplicate, Delete and Select all in that order', JSON.stringify(listed.filter((id) => !/edit\.(undo|redo)$/.test(id))) === JSON.stringify(expected.slice(2)), JSON.stringify(listed))
    await row('board-control-edit.selectAll')
    const all = await until(async () => JSON.stringify([...(await selection())].sort()) === JSON.stringify([...ids].sort()), 20)
    step('Edit › Select all selects everything on the page', all, JSON.stringify(await selection()))
    await row('board-control-edit.copy')
    await page.waitForTimeout(200)
    await row('board-control-edit.paste')
    let pasted = []
    const madeCopies = await until(async () => (pasted = (await h.shown()).filter((id) => !ids.includes(id))).length === 2, 40)
    step('Edit › Copy, then Paste, places a copy of both, selected', madeCopies && JSON.stringify([...(await selection())].sort()) === JSON.stringify([...pasted].sort()), `${JSON.stringify(pasted)} selected ${JSON.stringify(await selection())}`)
    await row('board-control-edit.cut')
    const cut = await until(async () => (await h.shown()).length === 2, 40)
    const afterCut = await h.shown()
    step('Edit › Cut takes the selection away', cut && pasted.every((id) => !afterCut.includes(id)), JSON.stringify(afterCut))
    await row('board-control-edit.paste')
    const back = await until(async () => (await h.shown()).length === 4, 40)
    step('and Paste puts what was cut back', back, `${(await h.shown()).length} shown`)
    const copies = await selection()
    await row('board-cmd-edit.delete')
    const deleted = await until(async () => (await h.shown()).length === 2, 40)
    const left = await h.shown()
    step('Edit › Delete deletes the selection', deleted && copies.length === 2 && copies.every((id) => !left.includes(id)) && ids.every((id) => left.includes(id)), `${JSON.stringify(copies)} selected; ${JSON.stringify(left)} shown`)
    await kit.getByTestId('board-canvas').focus()
    const first = await screen(380, 350)
    await page.mouse.click(first.x, first.y)
    await until(async () => JSON.stringify(await selection()) === JSON.stringify([ids[0]]), 20)
    await row('board-cmd-edit.duplicate')
    const duplicated = await until(async () => (await h.shown()).length === 3, 40)
    step('Edit › Duplicate copies the selected shape', duplicated, `${(await h.shown()).length} shown`)
    // Classic draws Undo and Redo once, as the ribbon's history group (the Edit menu has them in Menus).
    await kit.getByTestId('board-undo').click()
    step('Undo takes the copy away', await until(async () => (await h.shown()).length === 2, 40), `${(await h.shown()).length} shown`)
    await kit.getByTestId('board-redo').click()
    step('Redo puts it back', await until(async () => (await h.shown()).length === 3, 40), `${(await h.shown()).length} shown`)
    await kit.getByTestId('board-canvas').focus()
    await page.keyboard.press('Escape')
  }],
  // Arrange › Order is a submenu of four rows, each one element.reorder on the selection.
  ['order-rows', async () => {
    const [a, b, c] = await fresh([RECT, { ...RECT, frame: { ...RECT.frame, x: 340, y: 320 } }, { ...RECT, frame: { ...RECT.frame, x: 380, y: 340 } }])
    const order = async () => (await h.stored(await h.shown())).map((element) => element.ref)
    const row = async (name) => {
      await kit.getByTestId('ribbon-tab-Arrange').click()
      await kit.getByTestId(`board-control-arrange.${name}`).click()
    }
    await kit.getByTestId('ribbon-tab-Arrange').click()
    const listed = await kit.locator('[data-testid^="board-control-arrange."]').evaluateAll((nodes) => nodes.map((node) => node.getAttribute('data-testid')))
    step('Arrange › Order holds Bring to front, Bring forward, Send backward and Send to back', JSON.stringify(listed) === JSON.stringify(['bringToFront', 'bringForward', 'sendBackward', 'sendToBack'].map((name) => `board-control-arrange.${name}`)), JSON.stringify(listed))
    await kit.getByTestId('board-canvas').focus()
    const at = await screen(310, 310)
    await page.mouse.click(at.x, at.y)
    await until(async () => JSON.stringify(await selection()) === JSON.stringify([a]), 20)
    const start = JSON.stringify(await order())
    await row('bringToFront')
    const front = await until(async () => JSON.stringify(await order()) === JSON.stringify([b, c, a]), 40)
    step('Bring to front puts the selected shape on top', start === JSON.stringify([a, b, c]) && front, `${start} -> ${JSON.stringify(await order())}`)
    await row('sendBackward')
    const backward = await until(async () => JSON.stringify(await order()) === JSON.stringify([b, a, c]), 40)
    step('Send backward moves it one step down', backward, JSON.stringify(await order()))
    await row('bringForward')
    const forward = await until(async () => JSON.stringify(await order()) === JSON.stringify([b, c, a]), 40)
    step('Bring forward moves it one step up', forward, JSON.stringify(await order()))
    await row('sendToBack')
    const back = await until(async () => JSON.stringify(await order()) === JSON.stringify([a, b, c]), 40)
    step('Send to back puts it under the others', back, JSON.stringify(await order()))
    // Group, Ungroup and Lock run on the selection, without the parameters dialog.
    const arrange = async (id) => {
      await kit.getByTestId('ribbon-tab-Arrange').click()
      await kit.getByTestId(`board-cmd-${id}`).click()
    }
    await kit.getByTestId('board-canvas').focus()
    await page.keyboard.press(`${mod}+a`)
    await until(async () => (await selection()).length === 3, 20)
    await arrange('arrange.group')
    let group = null
    const grouped = await until(async () => {
      const now = await selection()
      group = now.length === 1 && ![a, b, c].includes(now[0]) ? now[0] : null
      return group != null && (await storedOne(group))?.kind === 'group'
    }, 40)
    step('Arrange › Group groups the selection, no dialog', grouped && (await kit.locator('.kui-dialog').count()) === 0, JSON.stringify(await selection()))
    await arrange('arrange.ungroup')
    const ungrouped = await until(async () => JSON.stringify([...(await selection())].sort()) === JSON.stringify([a, b, c].sort()) && !(await h.shown()).includes(group), 40)
    step('Arrange › Ungroup takes it apart, its members selected', ungrouped && (await kit.locator('.kui-dialog').count()) === 0, JSON.stringify(await selection()))
    // The clipboard payload does not carry `locked`: the canvas menu on a member says which it offers.
    const offers = async (row) => {
      await page.keyboard.press('Escape').catch(() => undefined)
      const at = await screen(310, 310)
      await page.mouse.click(at.x, at.y, { button: 'right' })
      const shown = await until(async () => (await kit.getByTestId('board-canvas-menu').count()) === 1, 20)
      const has = shown && (await kit.getByTestId(`board-canvas-menu-${row}`).count()) === 1
      await page.keyboard.press('Escape')
      return has
    }
    await arrange('element.lock')
    const locked = await until(() => offers('unlock'), 20)
    step('Arrange › Lock locks the selection, no dialog', locked && (await kit.locator('.kui-dialog').count()) === 0)
    await kit.getByTestId('board-canvas').focus()
    await page.keyboard.press(`${mod}+a`)
    await until(async () => (await selection()).length === 3, 20)
    await arrange('element.lock')
    step('and again unlocks it', await until(() => offers('lock'), 20))
    await kit.getByTestId('board-canvas').focus()
    await page.keyboard.press('Escape')
  }],
  // Page: Add page, Rename page, Duplicate page, Delete page, Move page (the rows View held before).
  ['page-rows', async () => {
    await fresh([RECT])
    const pages = async () => ((await h.inspect()).pages ?? []).map((item) => (typeof item === 'string' ? item : item.id))
    const row = async (id) => {
      await kit.getByTestId('ribbon-tab-Page').click()
      await kit.getByTestId(`board-cmd-${id}`).click()
    }
    await kit.getByTestId('ribbon-tab-Page').click()
    const listed = await kit.locator('[data-testid^="board-cmd-"], [data-testid^="board-control-"]').evaluateAll((nodes) => nodes.map((node) => node.getAttribute('data-testid')))
    step('Page lists Add, Rename, Duplicate, Delete and Move page', JSON.stringify(listed) === JSON.stringify(['add', 'rename', 'duplicate', 'delete', 'move'].map((name) => `board-cmd-page.${name}`)), JSON.stringify(listed))
    await kit.getByTestId('ribbon-tab-View').click()
    step('View holds no page row any more', (await kit.locator('[data-testid^="board-cmd-page."]').count()) === 0)
    const start = await pages()
    const home = await h.personPage()
    await row('page.add')
    const added = await until(async () => (await pages()).length === start.length + 1 && (await h.personPage()) !== home, 40)
    const made = await h.personPage()
    step('Page › Add page makes a page and shows it', added, `${JSON.stringify(start)} -> ${JSON.stringify(await pages())}, shown ${made}`)
    await row('page.duplicate')
    const duplicated = await until(async () => (await pages()).length === start.length + 2 && (await h.personPage()) !== made, 40)
    const copy = await h.personPage()
    step('Page › Duplicate page copies the page shown and shows the copy, no dialog', duplicated && (await kit.locator('.kui-dialog').count()) === 0, `${JSON.stringify(await pages())}, shown ${copy}`)
    await row('page.delete')
    const deleted = await until(async () => (await pages()).length === start.length + 1 && !(await pages()).includes(copy), 40)
    step('Page › Delete page deletes the page shown, no dialog', deleted && (await kit.locator('.kui-dialog').count()) === 0, JSON.stringify(await pages()))
    await row('page.move')
    const dialog = kit.locator('.kui-dialog')
    const asked = await until(async () => (await dialog.count()) === 1, 20)
    const fields = asked ? await dialog.locator('input').evaluateAll((inputs) => inputs.map((input) => input.value)) : []
    step('Page › Move page asks where, on the page shown', asked && fields.includes(await h.personPage()), JSON.stringify(fields))
    await page.keyboard.press('Escape')
    // Back to the page the scenario started on; the page it added goes.
    const extra = (await pages()).filter((id) => !start.includes(id))
    if (extra.length) await ai(extra.map((id) => ({ command: 'page.delete', params: { page: id } })))
    await until(async () => (await pages()).length === start.length, 40)
    await kit.getByTestId(`board-page-tab-${home}`).click()
    await until(async () => (await h.personPage()) === home, 40)
    await kit.getByTestId('ribbon-tab-Edit').click()
  }],
  // View: Zoom in, Zoom out, Zoom to fit, Actual size (the frame's zoom commands), Minimap and
  // Style panel (shown or hidden), and the three choices of Document theme.
  ['view-rows', async () => {
    await fresh([{ ...RECT, frame: { ...RECT.frame, x: 2400, y: 1600 } }])
    const zoom = () => board(() => window.kitBoard.viewport().zoom)
    const row = async (name) => {
      await kit.getByTestId('ribbon-tab-View').click()
      await kit.getByTestId(`board-control-view.${name}`).click()
    }
    await kit.getByTestId('ribbon-tab-View').click()
    const listed = await kit.locator('[data-testid^="board-cmd-"], [data-testid^="board-control-"]').evaluateAll((nodes) => nodes.map((node) => node.getAttribute('data-testid')))
    step('View lists Zoom in, Zoom out, Zoom to fit, Actual size, Minimap, Style panel and the document themes', JSON.stringify(listed) === JSON.stringify([...['zoomIn', 'zoomOut', 'zoomToFit', 'zoomToActual', 'minimap', 'stylePanel'].map((name) => `board-control-view.${name}`), ...['app', 'light', 'dark'].map((theme) => `board-control-document-theme-${theme}`)]), JSON.stringify(listed))
    const z0 = await zoom()
    await row('zoomIn')
    const zoomedIn = await until(async () => (await zoom()) > z0 * 1.1, 20)
    step('View › Zoom in zooms in', zoomedIn, `${z0} -> ${await zoom()}`)
    const z1 = await zoom()
    await row('zoomOut')
    await row('zoomOut')
    const zoomedOut = await until(async () => (await zoom()) < z1 / 1.3, 20)
    step('View › Zoom out zooms out', zoomedOut, `${z1} -> ${await zoom()}`)
    await row('zoomToActual')
    step('View › Actual size is 100%', await until(async () => near(await zoom(), 1, 0.001), 20), `${await zoom()}`)
    await row('zoomToFit')
    const fitted = await until(async () => {
      const v = await board(() => window.kitBoard.viewport())
      return v.x <= 2400 && v.y <= 1600 && v.x + v.width / v.zoom >= 2560 && v.y + v.height / v.zoom >= 1700
    }, 20)
    step('View › Zoom to fit shows the whole board', fitted, JSON.stringify(await board(() => window.kitBoard.viewport())))
    step('the minimap is shown', (await kit.getByTestId('board-minimap').count()) === 1)
    await row('minimap')
    step('View › Minimap hides it', await until(async () => (await kit.getByTestId('board-minimap').count()) === 0, 20))
    await row('minimap')
    step('and shows it again', await until(async () => (await kit.getByTestId('board-minimap').count()) === 1, 20))
    step('the style panel is shown', (await kit.getByTestId('board-style').count()) === 1)
    await row('stylePanel')
    step('View › Style panel hides it', await until(async () => (await kit.getByTestId('board-style').count()) === 0, 20))
    await row('stylePanel')
    step('and shows it again', await until(async () => (await kit.getByTestId('board-style').count()) === 1, 20))
    await board(() => window.kitBoard.setViewport({ x: 0, y: 0, zoom: 1 }))
    await kit.getByTestId('ribbon-tab-Edit').click()
  }],
])

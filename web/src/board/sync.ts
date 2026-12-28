/**
 * The page's KDM state of the board and the engine's fragments (design note 4.1–4.2, R2c).
 *
 * The page holds a KDM state of the engine worker's board, loaded from the engine's snapshot and
 * kept in step by pulling the worker's changes, in order, after every change (a command, an agent,
 * undo). It never writes the KDM state. Each pull reads the changed elements into the page
 * view and asks the engine for the fragments whose appearance changed (`elementSvg` with the
 * revisions the page already has); everything is fetched once at open, in batches of 500, so
 * panning and zooming fetch nothing.
 */
import { parseSchema, KdmState, type TextRun } from '@kition/base/kdm'
import schemaJson from '../../../crates/kdm/kdm-model/model/schema.json'
import type { Rect } from './geometry'
import { BoardView } from './model'
import { readOutlines } from './outline'
import { parseRoutes, RouteQuery, type Route, type RouteRequest } from './route'

/** The keys of a field that describe its stored value (`KitModel` M31); they change no write. */
const DESCRIPTION_KEYS = new Set(['type', 'entries', 'prefixes', 'entriesType', 'description', 'valueKind', 'const', 'format', 'items', 'tuple', 'oneOf', 'tag', 'variants'])
const LIMIT_KEYS = new Set(['minimum', 'maximum', 'multipleOf', 'nullable'])

type Json = Record<string, unknown>
const only = (object: Json, keep: (key: string) => boolean): Json => Object.fromEntries(Object.entries(object).filter(([key]) => keep(key)))
const each = (object: unknown, map: (value: Json) => Json): Json =>
  Object.fromEntries(Object.entries((object ?? {}) as Json).map(([key, value]) => [key, map(value as Json)]))

/**
 * The schema without the descriptions of its stored values (`definitions`, a field's `type`,
 * `items`, `description`, ..., a member's `unit`, a mark's value), which the `@kition/base` the
 * lockfile names (0.1.1-stage.20) predates and refuses. The page never writes its KDM state, so it
 * reads the same document either way; drop this once the lockfile names an sdk that reads them.
 */
function withoutDescriptions(schema: Json): Json {
  const field = (def: Json): Json => {
    const out = only(def, (key) => !DESCRIPTION_KEYS.has(key))
    if (def.members !== undefined) out.members = each(def.members, (member) => only(member, (key) => LIMIT_KEYS.has(key)))
    if (def.marks !== undefined) out.marks = each(def.marks, (mark) => only(mark, (key) => key === 'expand'))
    return out
  }
  const types = each(schema.types, (type) => ({ ...type, fields: each(type.fields, field) }))
  return { ...only(schema, (key) => key !== 'definitions'), types }
}

export const boardSchema = parseSchema(withoutDescriptions(schemaJson as Json))

/** What the page needs from the engine worker. */
export type BoardEngine = {
  snapshot(): Promise<Uint8Array>
  exportChanges(since: ArrayBuffer): Promise<{ changes: ArrayBuffer; blobs: ArrayBuffer }>
  elementSvg(request: string): Promise<string>
  /** The address a picture's asset loads from (`board/pictures.ts`), null when the host lacks it. */
  pictureUrl(ref: string): Promise<string | null>
  textMetrics(request: string): Promise<string>
  /** `shape.previews`'s answer: each shape's `outline`, what a bound end meets (design note 1.4). */
  shapePreviews(): Promise<unknown>
  /** `connector.getRoute`'s answer: connectors as the engine would draw them, nothing written. */
  connectorRoute(request: RouteRequest): Promise<unknown>
}

export type Lod = 'full' | 'low'

/**
 * Where the engine lays out an element's text, in the fragment's local frame (`TextFrame` in
 * `crates/render/scene/src/fragment.rs`): the lines wrap at the area's width when `wrap`, and are
 * placed from its top, or centred in it top to bottom (`middle`). The text box takes its geometry
 * from here.
 */
export type TextFrame = {
  area: Rect
  size: number
  weight: number
  /** The CSS `font-family` list text typed there is drawn with. */
  family: string
  lineHeight: number
  align: 'left' | 'center' | 'right'
  valign: 'top' | 'middle'
  wrap: boolean
  /** The colour the SVG paints the text in. */
  color: string
}

/** One element's fragment as the engine drew it. */
export type Fragment = {
  rev: number
  svg: string
  /** In the element's unrotated local frame when `local`, else in world coordinates. */
  box: Rect
  local: boolean
  size: { w: number; h: number } | null
  slot: Rect | null
  text: TextFrame | null
  /** The size of the largest letters it draws, in board units; 0 when it draws none. */
  letters: number
}

type TextAnswer = Omit<TextFrame, 'area'> & { area: [number, number, number, number] }

type Answer = {
  fragments: Array<{ id: string; rev: number; svg: string; box: [number, number, number, number]; frame: 'local' | 'world'; size?: [number, number]; slot?: [number, number, number, number]; text?: TextAnswer; letters?: number }>
  unchanged: string[]
  missing: string[]
  fontEpoch: number
}

const BATCH = 500
const box = ([x0, y0, x1, y1]: [number, number, number, number]): Rect => ({ x0, y0, x1, y1 })
const own = (bytes: Uint8Array) => bytes.slice().buffer as ArrayBuffer

/** The fragments the page has, by level of detail. */
export class FragmentStore {
  readonly full = new Map<string, Fragment>()
  readonly low = new Map<string, Fragment>()
  /** Fragment requests sent (the pan budget check counts them). */
  requests = 0

  constructor(private readonly engine: BoardEngine) {}

  of(lod: Lod) {
    return lod === 'full' ? this.full : this.low
  }

  /** Brings `ids` up to date at `lod`; answers the ids whose fragment changed or went. */
  async fetch(ids: readonly string[], lod: Lod): Promise<Set<string>> {
    const store = this.of(lod)
    const changed = new Set<string>()
    for (let at = 0; at < ids.length; at += BATCH) {
      const batch = ids.slice(at, at + BATCH)
      const known: Record<string, number> = {}
      for (const id of batch) {
        const fragment = store.get(id)
        if (fragment) known[id] = fragment.rev
      }
      this.requests += 1
      const answer = JSON.parse(await this.engine.elementSvg(JSON.stringify({ ids: batch, lod, known }))) as Answer
      for (const item of answer.fragments) {
        store.set(item.id, {
          rev: item.rev,
          svg: item.svg,
          box: box(item.box),
          local: item.frame === 'local',
          size: item.size ? { w: item.size[0], h: item.size[1] } : null,
          slot: item.slot ? box(item.slot) : null,
          text: item.text ? { ...item.text, area: box(item.text.area) } : null,
          letters: item.letters ?? 0,
        })
        changed.add(item.id)
      }
      for (const id of answer.missing) {
        if (store.delete(id)) changed.add(id)
      }
    }
    return changed
  }
}

/** The page side of an open board. */
export class BoardSync {
  readonly view: BoardView
  readonly fragments: FragmentStore
  private queue: Promise<unknown> = Promise.resolve()
  private closed = false
  private lowLoaded = false
  private readonly listeners = new Set<(changed: ReadonlySet<string>) => void>()
  /** `shape.previews`'s answer as the engine gave it at open (`null` when it failed). */
  previews: unknown = null

  private constructor(
    public kdmState: KdmState,
    private readonly engine: BoardEngine,
  ) {
    this.fragments = new FragmentStore(engine)
    this.view = new BoardView((id) => this.fragments.full.get(id)?.size ?? null)
  }

  /** Loads the engine's board into a page KDM state, its view, and every element's fragment. */
  static async open(engine: BoardEngine): Promise<BoardSync> {
    const kdmState = KdmState.load(boardSchema, await engine.snapshot())
    const sync = new BoardSync(kdmState, engine)
    sync.view.refresh(kdmState, null)
    await Promise.all([sync.fragments.fetch([...sync.view.elements.keys()], 'full'), sync.loadOutlines()])
    // The first import of a page KDM state is slow; warm it up now, not on the
    // first commit.
    const { changes } = await engine.exportChanges(own(kdmState.version().encode()))
    kdmState.importChanges(new Uint8Array(changes))
    return sync
  }

  /**
   * The shapes' outlines from the engine, so the page derives bound ends as the engine does; the
   * answer is kept whole (`previews`) for the shape library and the style panel's Shape section,
   * so the editor asks for it once. A failed or empty answer leaves every end on the box.
   */
  private async loadOutlines() {
    try {
      const answer = await this.engine.shapePreviews()
      this.previews = answer
      const outlines = readOutlines(answer)
      if (outlines.size) this.view.outlines = outlines
    } catch {
      // The box until a later open: the engine's fragments still draw the ends where they are.
    }
  }

  /** Called with the ids that changed after each pull that changed something. */
  subscribe(listener: (changed: ReadonlySet<string>) => void) {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  /** The low-detail fragments, fetched for every element the first time one is drawn too small to read (`ElementLayer`). */
  async loadLow() {
    if (this.lowLoaded) return
    this.lowLoaded = true
    await this.enqueue(async () => {
      await this.fragments.fetch([...this.view.elements.keys()], 'low')
    })
  }

  /**
   * Takes the engine's changes the page does not have yet. Answers once they are shown.
   *
   * `hint` names elements the caller knows the change touched (a command's answer): their
   * fragments (and their bound connectors') are asked for together with the changes, so a commit
   * waits for one round trip to the worker instead of two. The `known` revisions make a
   * wrong hint cost nothing but the request; whatever else the change touched is asked for after.
   */
  pull(hint: readonly string[] = []): Promise<void> {
    return this.enqueue(async () => {
      const early = new Set(hint.filter((id) => this.view.elements.has(id)))
      for (const id of this.view.connectorsOf(early)) early.add(id)
      let touched: Set<string>
      const fetching = early.size ? this.fetchLods([...early]) : Promise.resolve(new Set<string>())
      const fetchingChanges = this.engine.exportChanges(own(this.kdmState.version().encode()))
      const [fetchedEarly, exported] = await Promise.all([fetching, fetchingChanges.then(value => ({ value }), (error: unknown) => ({ error }))])
      try {
        if ('error' in exported) throw exported.error
        const { changes } = exported.value
        const updated = new Set(this.kdmState.importChanges(new Uint8Array(changes)))
        if (!updated.size && !fetchedEarly.size) return
        touched = updated.size ? this.view.refresh(this.kdmState, updated) : new Set()
      } catch (error) {
        // A live rebase replaces the pending lineage. Rebuild the read mirror inside the
        // existing canvas so the pointer, viewport and focused input keep their owners.
        if (!/stale|lineage|another line|different line/i.test(String(error))) throw error
        this.kdmState = KdmState.load(boardSchema, await this.engine.snapshot())
        touched = this.view.refresh(this.kdmState, null)
        early.clear()
      }
      if (this.closed) return
      // A connector's look follows its targets: ask for it again when they changed.
      const ask = new Set(touched)
      for (const id of this.view.connectorsOf(touched)) ask.add(id)
      const present = [...ask].filter((id) => this.view.elements.has(id) && !early.has(id))
      const gone = [...ask].filter((id) => !this.view.elements.has(id))
      for (const id of gone) {
        this.fragments.full.delete(id)
        this.fragments.low.delete(id)
      }
      const changed = present.length ? await this.fetchLods(present) : new Set<string>()
      for (const id of fetchedEarly) changed.add(id)
      for (const id of [...touched, ...gone]) changed.add(id)
      if (this.closed || !changed.size) return
      for (const listener of this.listeners) listener(changed)
    })
  }

  /**
   * The engine was given a font (`KitEngine.onResources`): text it had no glyphs for is laid out
   * again, so every fragment is asked for with its known revision, and the changed ones are shown.
   */
  fontsCame(): Promise<void> {
    return this.enqueue(async () => {
      if (this.closed) return
      const changed = await this.fetchLods([...this.view.elements.keys()])
      if (this.closed || !changed.size) return
      for (const listener of this.listeners) listener(changed)
    })
  }

  /** Brings `ids` up to date at every level of detail the page holds, in one go. */
  private async fetchLods(ids: string[]): Promise<Set<string>> {
    const [full, low] = await Promise.all([this.fragments.fetch(ids, 'full'), this.lowLoaded ? this.fragments.fetch(ids, 'low') : Promise.resolve(new Set<string>())])
    for (const id of low) full.add(id)
    return full
  }

  /** Connectors as the engine would draw them (`connector.getRoute`); nothing is written. */
  async routes(request: RouteRequest): Promise<Route[]> {
    return parseRoutes(await this.engine.connectorRoute(request))
  }

  /** A question at a time for a gesture's previews: `answer` hears the latest routes (`RouteQuery`). */
  routeQuery(answer: (routes: Route[]) => void): RouteQuery {
    return new RouteQuery((request) => this.routes(request), answer)
  }

  /** The engine's line layout (`textMetrics`), for checking it against the browser. */
  textMetrics(request: string) {
    return this.engine.textMetrics(request)
  }

  /** An element's text as runs with equal marks (`bold`, `italic`, `link`), counted in UTF-16 code units. */
  textRuns(id: string): TextRun[] {
    return this.kdmState.exists(id) ? this.kdmState.textDelta(id, 'text') : []
  }

  /** An element's `textFormat` (`plain` or `markdown`), `null` when it has none. */
  textFormat(id: string): string | null {
    const format = this.kdmState.exists(id) ? this.kdmState.get(id, 'textFormat') : null
    return typeof format === 'string' ? format : null
  }

  /** The address a picture's asset (`kition-asset:<sha256>`) loads from, null when the host lacks it. */
  pictureUrl(ref: string) {
    return this.engine.pictureUrl(ref)
  }

  close() {
    this.closed = true
    this.listeners.clear()
  }

  private enqueue(step: () => Promise<void>): Promise<void> {
    const next = this.queue.then(step, step)
    this.queue = next.catch(() => undefined)
    return next
  }
}

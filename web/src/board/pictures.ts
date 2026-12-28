/**
 * The board's pictures in the host's asset store (Kit UI protocol section 7k, `asset.put` and
 * `asset.get`; the kit asset standard). A picture element's `image` names its bytes as
 * `kition-asset:<sha256>` with its type, size, name and pixel size; the board never holds the
 * bytes. On the person's machine the host keeps them in the workspace's `.kition/objects/`, on
 * Kition One in its object store, and a copy sent to someone else is packed with them by the host.
 *
 * - Inserting (Insert › Picture, the rail's picture tool, a paste, a drop) keeps the bytes in the
 *   host's store first ([`keepPicture`]) and inserts the reference (`image.insert { image }`). A
 *   host without the asset store takes no picture: the insert is refused with the person's notice
 *   ([`PicturesUnavailable`]); the bytes never go into the board instead.
 * - Showing goes through one resolver ([`PictureResolver`]): the canvas's pictures load from the
 *   address it answers (`url`), and the engine, which draws the minimap, thumbnails and the
 *   exports to PNG, SVG and PDF itself, is handed the bytes of the pictures it shows
 *   (`feedEngine`: `wantedPictures`, then `addPicture`; not an edit, never saved). An export, a
 *   print and an agent's look wait for the pictures they draw ([`drawnWithPictures`], `hand`).
 *
 * The host's services come in as an [`AssetStore`] (the SDK's `putAsset`, `getAsset`, `assetUrl`
 * and `hostKeepsAssets`, wired in `App.tsx`), so this module runs without a browser in
 * `web/tests/pictures.mjs`.
 */
import { assetHashOf } from '@kition/base/protocol'
import type { Origin } from '@kition/base/kdm'

/** The host's asset services, as the SDK offers them. */
export type AssetStore = {
  /** Whether the host keeps assets (`asset.put` and `asset.get`). */
  keeps(): boolean
  /** Keeps the bytes; answers the reference, or null when the host keeps none. */
  put(bytes: Uint8Array, mime: string, name?: string): Promise<string | null>
  /** The bytes a reference names, or null when the host does not have them. */
  get(ref: string): Promise<{ bytes: ArrayBuffer; mime: string } | null>
  /** An address an `<image>` loads the asset from, or null when the host does not have it. */
  url(ref: string): Promise<string | null>
}

/**
 * A picture element's `image` value: the asset reference every kit stores (KitModel M30,
 * `{ asset: "kition-asset:<sha256>", mime, name?, size }`) with the board's pixel size beside it.
 */
export type PictureValue = { asset: string; mime: string; size: number; name?: string; pixelWidth?: number; pixelHeight?: number }

/** The largest picture the board takes, in bytes (the engine's `MAX_IMAGE_BYTES`). */
export const MAX_PICTURE_BYTES = 64 * 1024 * 1024

/** A picture refused because the host keeps no assets; its message is the person's notice. */
export class PicturesUnavailable extends Error {
  constructor(message: string) {
    super(message)
    this.name = 'PicturesUnavailable'
  }
}

/** Whether pictures can be inserted here: the host keeps assets. */
export function keepsPictures(store: AssetStore | null | undefined): store is AssetStore {
  return store != null && store.keeps()
}

/**
 * Keeps a picture's bytes in the host's store and answers the `image` value the board stores for
 * it. `unavailable` is the notice a host without the asset store refuses it with; `pixels` the
 * picture's pixel size when the browser could read it. Refuses empty and too large pictures.
 */
export async function keepPicture(
  store: AssetStore | null | undefined,
  picture: { bytes: Uint8Array; mime: string; name?: string; pixels?: { w: number; h: number } | null },
  unavailable: string,
): Promise<PictureValue> {
  if (!keepsPictures(store)) throw new PicturesUnavailable(unavailable)
  const { bytes, mime } = picture
  if (bytes.byteLength === 0) throw new Error('the picture is empty')
  if (bytes.byteLength > MAX_PICTURE_BYTES) throw new Error(`the picture is larger than ${MAX_PICTURE_BYTES} bytes`)
  const name = picture.name?.trim() || undefined
  const ref = await store.put(bytes, mime, name)
  if (!ref || !assetHashOf(ref)) throw new PicturesUnavailable(unavailable)
  const value: PictureValue = { asset: ref, mime, size: bytes.byteLength }
  if (name) value.name = name
  const pixels = picture.pixels
  if (pixels && Number.isInteger(pixels.w) && Number.isInteger(pixels.h) && pixels.w > 0 && pixels.h > 0) {
    value.pixelWidth = pixels.w
    value.pixelHeight = pixels.h
  }
  return value
}

/** What the resolver needs from the engine: the pictures it lacks, and a way to hand it bytes. */
export type PictureEngine = {
  /** The references of the shown pictures whose bytes the engine was not given. */
  wanted(): Promise<string[]>
  /** Hands the engine a picture's bytes; answers whether they were new to it. */
  give(ref: string, bytes: Uint8Array): Promise<boolean>
}

/**
 * The one place the editor turns a picture's reference into what shows it: an address for the
 * canvas (`url`) and the bytes for the engine (`feedEngine`, `give`). A reference the host does
 * not have resolves to null (the canvas keeps the placeholder) and is asked for again on the next
 * feed, since a copy unpacked meanwhile may bring it.
 */
export class PictureResolver {
  private readonly urls = new Map<string, Promise<string | null>>()
  private feeding: Promise<boolean> | null = null
  private again = false
  private readonly store: AssetStore | null
  private readonly engine: PictureEngine | null

  constructor(store: AssetStore | null, engine: PictureEngine | null) {
    this.store = store
    this.engine = engine
  }

  /** The address the canvas loads the picture `ref` from; null when the host does not have it. */
  url(ref: string): Promise<string | null> {
    if (!this.store || !assetHashOf(ref)) return Promise.resolve(null)
    let url = this.urls.get(ref)
    if (!url) {
      url = this.store.url(ref).catch(() => null)
      this.urls.set(ref, url)
      void url.then((found) => {
        if (!found) this.urls.delete(ref)
      })
    }
    return url
  }

  /** Hands the engine bytes it was just given by the person (an insert): no read from the host. */
  async give(ref: string, bytes: Uint8Array): Promise<boolean> {
    if (!this.engine) return false
    return this.engine.give(ref, bytes).catch(() => false)
  }

  /**
   * Hands the engine the bytes of every picture it shows and lacks, read from the host's store.
   * Answers whether the engine took any (what it draws changed). Calls made while one runs run
   * once more after it.
   */
  feedEngine(): Promise<boolean> {
    if (this.feeding) {
      this.again = true
      return this.feeding
    }
    const run = async (): Promise<boolean> => {
      let took = false
      do {
        this.again = false
        took = (await this.feedOnce()) || took
      } while (this.again)
      return took
    }
    this.feeding = run().finally(() => {
      this.feeding = null
    })
    return this.feeding
  }

  /**
   * Hands the engine the bytes of the pictures `refs`, read side by side; what has not come after
   * `wait` milliseconds is left to the next feed. Answers whether the engine took any.
   */
  async hand(refs: readonly string[], wait = DRAW_WAIT_MS): Promise<boolean> {
    const { store, engine } = this
    if (!store || !engine || !store.keeps() || !refs.length) return false
    const queue = [...refs]
    let [took, late] = [false, false]
    let timer: ReturnType<typeof setTimeout> | undefined
    const deadline = new Promise<void>((resolve) => {
      timer = setTimeout(() => {
        late = true
        resolve()
      }, wait)
    })
    const read = async () => {
      while (!late) {
        const ref = queue.shift()
        if (ref === undefined) return
        const asset = await store.get(ref).catch(() => null)
        if (asset && (await engine.give(ref, new Uint8Array(asset.bytes)).catch(() => false))) took = true
      }
    }
    await Promise.race([deadline, Promise.all(Array.from({ length: DRAW_READS }, read))])
    clearTimeout(timer)
    return took
  }

  private async feedOnce(): Promise<boolean> {
    if (!this.store || !this.engine || !this.store.keeps()) return false
    const wanted = await this.engine.wanted().catch(() => [] as string[])
    let took = false
    for (const ref of wanted) {
      const asset = await this.store.get(ref).catch(() => null)
      if (asset && (await this.engine.give(ref, new Uint8Array(asset.bytes)).catch(() => false))) took = true
    }
    return took
  }
}

/** How long a drawing waits for its pictures, all of them together, and how many it reads at once. */
const DRAW_WAIT_MS = 10_000
const DRAW_READS = 8

/** The commands that answer what the engine draws with the board's pictures. */
const DRAWN: ReadonlySet<string> = new Set(['file.export', 'file.print', 'file.render'])

/** The engine's `execute`; `origin` is absent for what the person does. */
type Execute = (command: string, params?: Record<string, unknown>, origin?: Origin, ...rest: never[]) => Promise<string>

/** What a drawing command means when it is asked for: the ids of the pages it names (null: none) and the pictures it draws that the engine lacks. */
export type Drawn = { pages: string[] | null; pictures: string[] }

/** What waiting for the pictures needs: the engine's `drawnBy` and `pageRange`, and the resolver's `hand`. */
export type Drawing = {
  drawnBy(command: string, params: Record<string, unknown>): Promise<Drawn>
  pageRange(ids: string[]): Promise<string>
  hand(refs: string[]): Promise<unknown>
}

/**
 * `execute`, drawing only after the engine was handed the bytes of the pictures the command draws.
 * The board can change while it waits, so the pages it names by number are the ones it named when it
 * was asked. `leftOut` gets the engine's sentence on the pictures it still had to draw as empty boxes
 * (the answer's `note`) when the person asked; an agent reads it in the answer.
 */
export function drawnWithPictures<E extends Execute>(execute: E, drawing: Drawing, leftOut: (note: string) => void): E {
  const run: Execute = async (command, params, origin, ...rest) => {
    if (!DRAWN.has(command)) return execute(command, params, origin, ...rest)
    // Parameters the engine cannot take are its own to refuse, when it runs the command.
    const drawn = await drawing.drawnBy(command, params ?? {}).catch(() => null)
    let given = params
    if (drawn?.pictures.length) {
      await drawing.hand(drawn.pictures)
      if (drawn.pages) given = { ...params, pages: await drawing.pageRange(drawn.pages) }
    }
    const answer = await execute(command, given, origin, ...rest)
    const { note } = JSON.parse(answer) as { note?: unknown }
    if (!origin && typeof note === 'string') leftOut(note)
    return answer
  }
  return run as E
}

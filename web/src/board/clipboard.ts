/**
 * The board's clipboard (design note 4.3): copy, cut and paste on the engine's `edit.copy`
 * and `edit.paste`, and pictures pasted or dropped on the canvas (kept in the host's asset store,
 * then `image.insert` with their reference, the picture tool's path; `board/pictures.ts`).
 *
 * The payload is the engine's (`application/x-kition-board+json`); the editor never builds one. A
 * copy keeps it here and also writes it to the system clipboard as text prefixed `kition-board:`
 * when the browser lets it (an embedded frame or headless WebKit may refuse). A paste places what
 * the system clipboard carries: a `kition-board:` text, and nothing when it carries something else
 * (the person copied that later). The copy kept here is for a clipboard that could not be read, or
 * that the copy never reached. Repeated pastes at one place step 16 units each; a new copy starts
 * again.
 *
 * A card names a workspace file relative to its board's folder, so what travels names it from the
 * workspace's root (`/Folder/Plan.md`), and a paste names it relative to the board it lands on. A
 * card that names its file from the root itself travels marked (`//Shared/Plan.md`) and stays so.
 */
import type { Point } from './geometry'
import type { PictureValue } from './pictures'
import { relativePath, rootedPath, steps } from './paths.ts'

export const PAYLOAD_MIME = 'application/x-kition-board+json'
/** What a board payload on the system clipboard starts with. */
const PREFIX = 'kition-board:'
/** The most elements a paste takes (the engine's `MAX_OBJECTS`), counting what is inside frames and groups. */
export const PASTE_LIMIT = 10_000
/** How far each repeated paste at the same place goes from the one before. */
export const PASTE_STEP = 16
/** How far each further picture of one paste or drop goes from the one before. */
export const PICTURE_STEP = 24
/** The longest side of a picture placed at its natural size, in board units. */
export const MAX_PICTURE_SIDE = 800
/** How long the editor waits for the system clipboard (or a picture's decoding) before going on without it. */
const WAIT_MS = 500

/** The picture types the board shows, by file extension (`PICTURE_EXTENSIONS` in tools.ts). */
export const PICTURE_MIME: Readonly<Record<string, string>> = { png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp', svg: 'image/svg+xml' }
const PICTURE_TYPES = new Set(Object.values(PICTURE_MIME))

export type Payload = { mime: string; version: number; elements: unknown[] }

/** The last copy made here. */
let held: Payload | null = null
/** Whether the last copy also reached the system clipboard. */
let reachedSystem = false
/** The copy under way, which a paste waits for. */
let copying: Promise<void> | null = null
/** The last paste's place and how many pastes in a row went there. */
let repeat: { at: Point; count: number } | null = null

function isPayload(value: unknown): value is Payload {
  const payload = value as Payload | null
  return payload != null && typeof payload === 'object' && payload.mime === PAYLOAD_MIME && Array.isArray(payload.elements) && payload.elements.length > 0
}

function parse(text: string | null): Payload | null {
  if (!text?.startsWith(PREFIX)) return null
  try {
    const value: unknown = JSON.parse(text.slice(PREFIX.length))
    return isPayload(value) ? value : null
  } catch {
    return null
  }
}

/** `payload` with each card's target path passed through `path`. */
function withPaths(payload: Payload, path: (target: string) => string): Payload {
  const elements = payload.elements.map((element) => {
    const card = (element as { card?: { target?: { path?: unknown } } } | null)?.card
    const target = card?.target?.path
    if (typeof target !== 'string') return element
    return { ...(element as object), card: { ...card, target: { ...card?.target, path: path(target) } } }
  })
  return { ...payload, elements }
}

/** `promise`'s value, or null when it fails or takes longer than `ms`. */
function within<T>(promise: Promise<T>, ms: number): Promise<T | null> {
  return Promise.race([promise.catch(() => null), new Promise<null>((resolve) => window.setTimeout(() => resolve(null), ms))])
}

/** A reading engine command (`mutates: false`), answered as parsed JSON or null. */
export type Query = (command: string, params: Record<string, unknown>) => Promise<unknown>

/** Copies `ids` of the board at the workspace path `board` and everything inside them; answers whether the engine gave a payload. */
export function copy(query: Query, ids: readonly string[], board: string): Promise<boolean> {
  const run = (async () => {
    const copied = await query('edit.copy', { ids: [...ids] })
    if (!isPayload(copied)) return false
    const payload = withPaths(copied, (path) => (path.startsWith('/') ? `/${path}` : rootedPath(board, path)))
    held = payload
    repeat = null
    reachedSystem = false
    const clipboard = typeof navigator === 'undefined' ? undefined : navigator.clipboard
    if (clipboard?.writeText) reachedSystem = (await within(clipboard.writeText(PREFIX + JSON.stringify(payload)).then(() => true), WAIT_MS)) === true
    return true
  })().catch(() => false)
  const settled = run.then(() => undefined)
  copying = settled
  void settled.then(() => {
    if (copying === settled) copying = null
  })
  return run
}

/** Whether a paste has a copy to place without asking the system clipboard. */
export function holding(): boolean {
  return held != null
}

/** What a paste event, a drop or the system clipboard carries, read while the event lasts (its data empties afterwards); `read`: the browser let the page see it. */
export type Carried = { files: File[]; text: string | null; stale: boolean; read: boolean }

/** The picture type of `file` (its own type, else its extension's), or null when it is no picture the board shows. */
export function pictureMime(file: { type: string; name: string }): string | null {
  if (PICTURE_TYPES.has(file.type)) return file.type
  const extension = file.name.slice(file.name.lastIndexOf('.') + 1).toLowerCase()
  return PICTURE_MIME[extension] ?? null
}

/** The pictures and the text of a paste's `clipboardData` or a drop's `dataTransfer`. */
export function carried(data: DataTransfer | null | undefined): Carried {
  const files: File[] = []
  let text: string | null = null
  let read = false
  if (data) {
    try {
      files.push(...Array.from(data.files ?? []))
      // Some browsers list a pasted picture only among the items.
      if (!files.length)
        for (const item of Array.from(data.items ?? [])) {
          const file = item.kind === 'file' ? item.getAsFile() : null
          if (file) files.push(file)
        }
      text = data.getData('text/plain') || null
      // An event that lists nothing at all is one the browser gave nothing to.
      read = data.types.length > 0
    } catch {
      // A browser that does not let the page read it: nothing carried.
    }
  }
  // A text read while a copy is under way is older than that copy.
  return { files: files.filter((file) => pictureMime(file) != null), text, stale: copying != null, read }
}

/** The system clipboard's text, when the browser lets the editor read it in time and it could matter. */
export async function systemText(): Promise<Carried> {
  const stale = copying != null
  const clipboard = typeof navigator === 'undefined' ? undefined : navigator.clipboard
  const text = clipboard?.readText && (reachedSystem || !held) ? await within(clipboard.readText(), WAIT_MS) : null
  return { files: [], text, stale, read: text != null }
}

/**
 * The payload a paste places on the board at the workspace path `board`: the board text the system
 * clipboard carries, or null when it carries something else. Where it says nothing of the last copy
 * here (it could not be read, was read before that copy, or the copy never reached it), that copy.
 */
export async function payloadFor(from: Carried | null, board: string): Promise<Payload | null> {
  if (copying) await copying
  const seen = from != null && from.read && !from.stale && (reachedSystem || !held)
  const payload = seen ? parse(from.text) : held
  return payload && withPaths(payload, (path) => (path.startsWith('//') ? path.slice(1) : path.startsWith('/') ? relativePath(board, path) : path))
}

/** `payload` without the board cards that show the board at the workspace path `board` itself. */
export function withoutBoard(payload: Payload, board: string): Payload {
  const own = `/${steps(board).join('/')}`
  const shows = (element: unknown) => {
    const card = (element as { card?: { kind?: unknown; target?: { path?: unknown } } } | null)?.card
    const path = card?.target?.path
    return card?.kind === 'board' && typeof path === 'string' && rootedPath(board, path) === own
  }
  return { ...payload, elements: payload.elements.filter((element) => !shows(element)) }
}

/** Where a paste at `at` puts the copies' top-left: one step further for each paste in a row at the same place. */
export function pastePlace(at: Point): Point {
  const again = repeat != null && Math.abs(repeat.at.x - at.x) < 0.5 && Math.abs(repeat.at.y - at.y) < 0.5
  const count = again && repeat ? repeat.count + 1 : 0
  repeat = { at, count }
  return { x: at.x + count * PASTE_STEP, y: at.y + count * PASTE_STEP }
}

/** A picture's size in pixels, as the browser decodes it; null when it cannot. */
async function naturalSize(bytes: Uint8Array, mime: string): Promise<{ w: number; h: number } | null> {
  const url = URL.createObjectURL(new Blob([bytes.slice().buffer as ArrayBuffer], { type: mime }))
  try {
    const image = new Image()
    image.src = url
    const decoded = await within(image.decode().then(() => true), WAIT_MS * 4)
    return decoded && image.naturalWidth > 0 && image.naturalHeight > 0 ? { w: image.naturalWidth, h: image.naturalHeight } : null
  } finally {
    URL.revokeObjectURL(url)
  }
}

/** Keeps a picture in the host's asset store and answers its `image` value (`keepPicture` in pictures.ts, wired in App.tsx). */
export type KeepPicture = (picture: { bytes: Uint8Array; mime: string; name?: string; pixels: { w: number; h: number } | null }) => Promise<PictureValue>

/**
 * `image.insert`'s parameters for a picture's bytes (the picture tool, a paste and a drop): the
 * bytes go to the host's asset store (`keep`, which refuses where the host keeps none) and the
 * board gets their reference, centred on `centre` at the picture's natural size, at most 800 units
 * on its longer side (320 × 240 when the browser cannot read its size).
 */
export async function pictureParams(keep: KeepPicture, bytes: Uint8Array, mime: string, name: string, alt: string, centre: Point | null): Promise<Record<string, unknown>> {
  const natural = await naturalSize(bytes, mime)
  const image = await keep({ bytes, mime, name, pixels: natural })
  const scale = natural ? Math.min(1, MAX_PICTURE_SIDE / Math.max(natural.w, natural.h)) : 1
  const size = natural ? [natural.w * scale, natural.h * scale] : [320, 240]
  const params: Record<string, unknown> = { image }
  if (alt) params.altText = alt
  // Without a centre the engine places it right of the content, at its pixel size.
  if (centre) params.frame = { x: centre.x - size[0] / 2, y: centre.y - size[1] / 2, width: size[0], height: size[1] }
  return params
}

/**
 * The person's view of the board (Kit UI protocol section 7n, capability `view-state`): the page
 * shown and the camera (`x`, `y`: the view's top-left corner in board units; `zoom`), kept by the
 * host per person and device, never in the file. Read when the board opens, before the canvas
 * draws (a remembered page that is gone leaves the first page; the camera is kept to the page's
 * content); written a second after the view stops changing, when the page changes, when the page
 * goes away and after each save (`useKitSession`'s `viewState`). A read-only person's view is kept
 * too; a write the host refuses changes nothing else.
 */
import { useCallback, useEffect, useRef, useState } from 'react'
import { readViewState, writeViewState, type HostConnection, type KitViewState } from '@kition/base/editor'
import type { Rect } from './geometry'

export type Camera = { x: number; y: number; zoom: number }
export type BoardViewState = { v: 1; page?: string; camera?: Camera }

/** How long the view rests before it is written, ms. */
export const VIEW_STATE_PAUSE_MS = 1000

const finite = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value)

/** A kept view state, or null for anything else (another version, a malformed one). */
export function parseViewState(state: unknown): BoardViewState | null {
  const value = state as { v?: unknown; page?: unknown; camera?: { x?: unknown; y?: unknown; zoom?: unknown } } | null
  if (!value || typeof value !== 'object' || value.v !== 1) return null
  const out: BoardViewState = { v: 1 }
  if (typeof value.page === 'string' && value.page) out.page = value.page
  const camera = value.camera
  if (camera && finite(camera.x) && finite(camera.y) && finite(camera.zoom) && camera.zoom > 0) out.camera = { x: camera.x, y: camera.y, zoom: camera.zoom }
  return out
}

/**
 * `camera` kept to the page: the zoom within `[min, max]`, and the middle of the view moved into
 * `content` (the page's elements) when it is outside, so the view shows some of the page. An
 * empty page keeps the camera where it was.
 */
export function clampCamera(camera: Camera, size: { width: number; height: number }, content: Rect | null, min: number, max: number): Camera {
  const zoom = Math.min(max, Math.max(min, camera.zoom))
  if (!content || !(size.width > 0) || !(size.height > 0)) return { ...camera, zoom }
  const half = { x: size.width / zoom / 2, y: size.height / zoom / 2 }
  const middle = { x: camera.x + half.x, y: camera.y + half.y }
  const inside = { x: Math.min(content.x1, Math.max(content.x0, middle.x)), y: Math.min(content.y1, Math.max(content.y0, middle.y)) }
  return { x: inside.x - half.x, y: inside.y - half.y, zoom }
}

type Options = {
  host: HostConnection
  /** The open engine (a new one is a new document). */
  doc: unknown
  /** The pages the board has and the page shown, from the engine's `inspect()`. */
  pages: readonly { id: string }[] | null
  page: string | null
  /** Shows a page (`page.activate`: view state, no edit). */
  activate: (page: string) => Promise<unknown>
  /** The canvas's camera now, or null before it is laid out. */
  camera: () => Camera | null
}

export type BoardViewStateKeeper = {
  /** The kept view was read (and its page shown): the canvas may draw. */
  ready: boolean
  /** The camera to open with, once ready; null for the canvas's own (the content fitted). */
  camera: Camera | null
  /** The canvas's view moved: written once it rests. */
  moved: () => void
  /** The view as kept now, for `useKitSession`'s `viewState` (undefined until ready). */
  current: () => KitViewState | undefined
}

/** Reads the kept view as a board opens and keeps the person's view as it changes. */
export function useBoardViewState({ host, doc, pages, page, activate, camera }: Options): BoardViewStateKeeper {
  const path = host.init.document.path
  // A host that keeps no view state (no capability `view-state`) has nothing to read: the board
  // draws at once, as it opened before views were kept.
  const keeps = host.files.viewState !== undefined
  const [restored, setRestored] = useState<{ doc: unknown; camera: Camera | null } | null>(null)
  const reading = useRef<unknown>(null)
  const wanted = useRef<string | null>(null)
  const latest = useRef({ page, camera, activate })
  latest.current = { page, camera, activate }
  // Ready once the kept view is read and its page is shown (or could not be): then for good.
  const read = !keeps || (restored !== null && restored.doc === doc)
  const settled = useRef<unknown>(null)
  if (read && settled.current !== doc && (wanted.current === null || page === wanted.current)) settled.current = doc
  const ready = read && settled.current === doc
  const readyRef = useRef(ready)
  readyRef.current = ready

  // Read once per opened document, before the canvas draws; show the kept page when it is there.
  const known = pages !== null
  useEffect(() => {
    if (!keeps || !doc || !known || reading.current === doc) return
    reading.current = doc
    let current = true
    void (async () => {
      const kept = parseViewState((await readViewState(host.files, path))?.state ?? null)
      const listed = kept?.page && pages?.some((item) => item.id === kept.page) ? kept.page : null
      if (listed && listed !== latest.current.page) {
        wanted.current = listed
        await latest.current.activate(listed).catch(() => {
          wanted.current = null
        })
      }
      // A camera belongs to its page: a page that is gone takes the canvas's own view.
      if (current) setRestored({ doc, camera: kept?.camera && (!kept.page || listed || kept.page === latest.current.page) ? kept.camera : null })
    })()
    return () => {
      current = false
      if (reading.current === doc) reading.current = null
    }
    // The pages are read once, as the document opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [doc, host, keeps, known, path])

  const current = useCallback((): KitViewState | undefined => {
    if (!readyRef.current) return undefined
    const shown = latest.current.page
    const view = latest.current.camera()
    const state: BoardViewState = { v: 1, ...(shown ? { page: shown } : {}), ...(view ? { camera: { x: view.x, y: view.y, zoom: view.zoom } } : {}) }
    return { state }
  }, [])

  const written = useRef<string | null>(null)
  const write = useCallback(() => {
    const value = keeps ? current() : undefined
    if (!value) return
    const text = JSON.stringify(value.state)
    if (text === written.current) return
    written.current = text
    void writeViewState(host.files, path, value)
  }, [current, host, keeps, path])

  const timer = useRef<number | null>(null)
  const moved = useCallback(() => {
    if (!keeps || !readyRef.current) return
    if (timer.current !== null) window.clearTimeout(timer.current)
    timer.current = window.setTimeout(() => {
      timer.current = null
      write()
    }, VIEW_STATE_PAUSE_MS)
  }, [keeps, write])

  // Another page shown: written at once.
  useEffect(() => {
    if (ready) write()
  }, [page, ready, write])

  // The page going away (closed, reloaded, hidden): written at once.
  useEffect(() => {
    const away = () => {
      if (timer.current !== null) window.clearTimeout(timer.current)
      timer.current = null
      write()
    }
    const hidden = () => {
      if (document.visibilityState === 'hidden') away()
    }
    window.addEventListener('pagehide', away)
    document.addEventListener('visibilitychange', hidden)
    return () => {
      window.removeEventListener('pagehide', away)
      document.removeEventListener('visibilitychange', hidden)
      away()
    }
  }, [write])

  return { ready, camera: ready && restored !== null && restored.doc === doc ? restored.camera : null, moved, current }
}

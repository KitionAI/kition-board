import type { GestureContext } from './types'

/** Hold the host grant across native events. The release can arrive while the host
 * is still answering. In that case finish waits for the answer before committing. */
export class GestureHold {
  private release: (() => void) | null = null
  private cancelled = false
  private readonly ready: Promise<boolean>
  constructor(ctx: GestureContext, ids: readonly string[]) {
    this.ready = new Promise(resolve => {
      void ctx.hold(ids, async () => {
        if (this.cancelled) { resolve(false); return }
        await new Promise<void>(drop => {
          this.release = drop
          resolve(true)
        })
      }).then(granted => { if (!granted) resolve(false) }, () => resolve(false))
    })
  }

  async granted() {
    return await this.ready && !this.cancelled
  }

  close() {
    this.cancelled = true
    this.release?.()
  }
}

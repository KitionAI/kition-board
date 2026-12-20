// The ids at the agent's boundary in the browser tests. An agent names an element `shape:<identity>`
// and a page `page:<identity>`, in what it sends and in what `ai/inspect`, `ai/run` and a draft's
// comparison answer; the editor (its canvas, tabs and `window.kitBoard`) and these tests name them by
// their identities. `agentSteps` writes the identities of a run's steps as the agent's ids, and
// `identities` reads an answer's ids back as identities, so a test's checks compare like with like.
// Comment threads and comments (`thread:…`, `comment:…`) pass as they are.

// A KDM object id: 22 base-62 digits as the KDM mints it since 2026-12-17 (kition-sdk ids-1217), or a
// lowercase hyphenated UUID as it minted them before (older files keep theirs).
const IDENTITY = '(?:[0-9A-Za-z]{22}|[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})'
const BARE = new RegExp(`^${IDENTITY}$`)
const TYPED = new RegExp(`^(?:shape|page):(${IDENTITY})$`)

const map = (value, string) => {
  if (typeof value === 'string') return string(value)
  if (Array.isArray(value)) return value.map((item) => map(item, string))
  if (value && typeof value === 'object') return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, map(item, string)]))
  return value
}

/** `value` with every `shape:…` and `page:…` id read as its identity. */
export const identities = (value) => map(value, (text) => TYPED.exec(text)?.[1] ?? text)

/** `steps` with every identity written as the agent names it: `page:…` for one of `pages`, else `shape:…`. */
export const agentSteps = (steps, pages) =>
  steps.map((step) => ({ ...step, params: map(step.params ?? {}, (text) => (BARE.test(text) ? `${pages.has(text) ? 'page' : 'shape'}:${text}` : text)) }))

/** The board's page identities, as the live document's `ai/inspect` lists them. */
export const pageIdentities = async (page) =>
  new Set(
    await page.evaluate(async () => {
      const answer = await window.devHost.connection().ai.inspect()
      return (answer.details ?? answer).pages.map((listed) => listed.id.replace(/^page:/, ''))
    }),
  )

/** `ai/run` of `steps` (identities) as the agent sends them, its answer read as identities. */
export const agentRun = async (page, steps, ...rest) =>
  identities(await page.evaluate(async ([steps, rest]) => window.devHost.connection().ai.run(steps, ...rest), [agentSteps(steps, await pageIdentities(page)), rest]))

/** `ai/inspect`'s answer read as identities. */
export const agentInspect = async (page, options) =>
  identities(await page.evaluate(async (options) => window.devHost.connection().ai.inspect(options), options))

/**
 * `ai/run` of `steps` as the host's own change (`origin: 'system'`), which names objects by their
 * identities: a scene's setup and its reads by commands the editor keeps for itself (closed to
 * agents: `edit.copy`, `frame.add`, …). The answer read as identities.
 */
export const hostRun = async (page, steps) =>
  identities(await page.evaluate(async (steps) => window.devHost.connection().ai.run(steps, false, { origin: 'system' }), steps))

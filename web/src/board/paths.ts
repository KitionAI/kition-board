/**
 * Workspace paths as a board stores them: relative to the board's folder, or from the workspace's
 * root with a leading `/`.
 */

/** The steps of a path, from the folder down. */
export const steps = (path: string) => path.split('/').filter((step) => step && step !== '.')

/** `path` (a workspace path) as seen from the folder of `from` (the board's workspace path). */
export function relativePath(from: string, path: string): string {
  const base = steps(from).slice(0, -1)
  const parts = steps(path)
  let shared = 0
  while (shared < base.length && shared < parts.length - 1 && base[shared] === parts[shared]) shared += 1
  return [...base.slice(shared).map(() => '..'), ...parts.slice(shared)].join('/')
}

/** `path` as the board at `from` stores it, from the workspace's root; one that leaves the workspace stays as it is. */
export function rootedPath(from: string, path: string): string {
  if (path.startsWith('/')) return path
  const out = steps(from).slice(0, -1)
  for (const step of steps(path)) {
    if (step !== '..') out.push(step)
    else if (out.pop() === undefined) return path
  }
  return `/${out.join('/')}`
}

/** The workspace path, as a host takes one, of the file the board at `from` stores as `path`; `null` for one that leaves the workspace. */
export function workspacePath(from: string, path: string): string | null {
  const rooted = rootedPath(from, path)
  return rooted.startsWith('/') ? steps(rooted).join('/') : null
}

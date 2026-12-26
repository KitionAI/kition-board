/**
 * What closing a text box writes. In a live-editing session an element's text is written while it is
 * typed (`element.setText` for each change), so nothing is left to write when the box closes; a
 * connector's label is written once, by `connector.setLabel`, when the box commits, in every session.
 * One answer to "is it written as it is typed" serves the box and its commit.
 *
 * A box nobody typed in writes nothing, and one typed in never takes back what someone else wrote
 * meanwhile: an element's text is merged by the engine (`baseText`), a connector's label, which has
 * no such merge, stays theirs and the person is told (`stale`).
 */
import type { TextEditing } from '../canvas/TextEditor'

type Edited = Pick<TextEditing, 'id' | 'kind' | 'opened'>

/** Whether what is typed in the box is written as it is typed (`live`: the session co-edits text). */
export function writtenLive(live: boolean, editing: Edited): boolean {
  return live && editing.id != null && editing.kind !== 'connector'
}

export type TextWrite = { command: 'connector.setLabel' | 'element.setText'; params: { id: string; text: string; baseText?: string } }

/**
 * The command that writes `value` when the box over an existing element closes; null when there is
 * nothing to write: it is stored already (`stored`), it is written while typed, or it is the text the
 * box opened with. `stale`: a connector's label that changed under the box.
 */
export function textCommit(live: boolean, editing: Edited, value: string, stored: string): TextWrite | 'stale' | null {
  const { id, kind, opened } = editing
  if (id == null || value === stored || value === opened || writtenLive(live, editing)) return null
  const changed = opened !== undefined && opened !== stored
  if (kind === 'connector') return changed ? 'stale' : { command: 'connector.setLabel', params: { id, text: value } }
  return { command: 'element.setText', params: { id, text: value, ...(changed ? { baseText: opened } : {}) } }
}

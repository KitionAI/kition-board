/**
 * What closing a text box writes. In a live-editing session an element's text is written while it is
 * typed (`element.setText` for each change), so nothing is left to write when the box closes; a
 * connector's label is written once, by `connector.setLabel`, when the box commits, in every session.
 * One answer to "is it written as it is typed" serves the box and its commit.
 */
import type { TextEditing } from '../canvas/TextEditor'

type Edited = Pick<TextEditing, 'id' | 'kind'>

/** Whether what is typed in the box is written as it is typed (`live`: the session co-edits text). */
export function writtenLive(live: boolean, editing: Edited): boolean {
  return live && editing.id != null && editing.kind !== 'connector'
}

/** The command that writes `value` when the box over an existing element closes, or null when it is written already (`stored`). */
export function textCommit(live: boolean, editing: Edited, value: string, stored: string): { command: 'connector.setLabel' | 'element.setText'; params: { id: string; text: string } } | null {
  const { id, kind } = editing
  if (id == null || value === stored || writtenLive(live, editing)) return null
  return { command: kind === 'connector' ? 'connector.setLabel' : 'element.setText', params: { id, text: value } }
}

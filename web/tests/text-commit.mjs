// What closing a text box writes, without a browser: node tests/text-commit.mjs. In a live-editing
// session a text is written while it is typed, and a connector's label only when its box closes:
// every text typed is written by the one or the other (web/src/board/textCommit.ts).
import { textCommit, writtenLive } from '../src/board/textCommit.ts'

let failures = 0
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}${detail ? ` - ${detail}` : ''}`)
}

const arrow = { id: 'c1', kind: 'connector' }
for (const live of [false, true]) {
  const session = live ? 'a live session' : 'a session of its own'
  const written = textCommit(live, arrow, 'approves', '')
  step(`a connector's label is written when its box closes, in ${session}`, written?.command === 'connector.setLabel' && written.params.id === 'c1' && written.params.text === 'approves', JSON.stringify(written))
  step(`an emptied label too, in ${session}`, textCommit(live, arrow, '', 'approves')?.params.text === '')
  step(`a label left as it was writes nothing, in ${session}`, textCommit(live, arrow, 'approves', 'approves') === null)
  for (const kind of ['shape', 'text', 'frame', 'card']) {
    const box = { id: 'e1', kind }
    const closing = textCommit(live, box, 'next', 'before')
    step(`a ${kind}'s text is written once, in ${session}`, writtenLive(live, box) === live && (closing === null) === live && (live || closing.command === 'element.setText'), JSON.stringify(closing))
  }
}
// The box shows the text it opened with; someone else wrote another meanwhile.
for (const live of [false, true]) {
  const session = live ? 'a live session' : 'a session of its own'
  const opened = { ...arrow, opened: 'Draft' }
  step(`closing a label nobody typed in leaves what someone else wrote, in ${session}`, textCommit(live, opened, 'Draft', 'Approved') === null)
  step(`a label typed over one that changed meanwhile is not written, and the person hears, in ${session}`, textCommit(live, opened, 'Draft 2', 'Approved') === 'stale')
  step(`one typed as someone else did is no conflict, in ${session}`, textCommit(live, opened, 'Approved', 'Approved') === null)
  step(`one typed over an unchanged label is written, in ${session}`, textCommit(live, opened, 'Draft 2', 'Draft')?.params.text === 'Draft 2')
}
{
  const opened = { id: 'e1', kind: 'shape', opened: 'Draft' }
  step("closing a shape's text nobody typed in writes nothing", textCommit(false, opened, 'Draft', 'Approved') === null)
  step('one typed over a text that changed meanwhile is merged with it', JSON.stringify(textCommit(false, opened, 'Draft 2', 'Approved')?.params) === '{"id":"e1","text":"Draft 2","baseText":"Draft"}')
  step('over an unchanged one it is written as it is', JSON.stringify(textCommit(false, opened, 'Draft 2', 'Draft')?.params) === '{"id":"e1","text":"Draft 2"}')
}
step('a new text is made by its own command, never written live', !writtenLive(true, { id: null, kind: 'new-text' }) && textCommit(true, { id: null, kind: 'new-text' }, 'a', '') === null)

console.log(failures ? `${failures} failed` : 'all passed')
process.exit(failures ? 1 : 0)

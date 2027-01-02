# Changelog

Changes to Kition Board, newest first. A version is the `version` in `kit.json`.

## Unreleased

## 0.2.2027010117

- A Mermaid flowchart keeps links right after a style class, even without a space. In `A:::warm---B` both the preview
  and the imported board used to leave out the line and B.

- Moving a group or frame into another container with `element.reparent` keeps its members inside it, even when
  the list names them too, as the list returned by Paste does.

- After a text switches to or from Markdown, a connector copied alone to another page keeps its end where it met
  the text. It used to jump back to the text's old size.

- Replacing a freehand stroke's points with fewer than two or with null leaves the drawing intact and reports the error.

- A folded mind-map branch no longer leaves blank space around a page when it is exported or printed.
  A distant hidden node could even make a small map too large to export as PNG.

## 0.2.2026123007

- Changes since 0.2.2026122913.

## 0.2.2026122913

- Changes since 0.2.2026122821.

## 0.2.2026122821

- View > Document theme draws the board light or dark while the app keeps its own theme. The choice is the person's, for every board, and is not written into the board.

## 0.2.2026122801

- Text set in serif or in monospace, and code in a Markdown text, is drawn in a font the kit brings, Lora and JetBrains Mono, in the editor, a preview and an export alike, and its box is as wide as its letters. The box was guessed at 0.6 of the size a letter, the editor showed whatever font the browser had, and a preview or an export left the text out. The fonts are read once a board has such text.
- A preview or an export draws letters one by one, as the editor does: `->` was drawn as an arrow.
- A connector's label typed while others are on the board is written. It was dropped when the box closed. When someone else changed the label meanwhile, theirs stays and the editor says so.
- A paste places what is on the clipboard. After a copy on the board, words copied elsewhere brought the older elements back.
- A file card pasted on a board in another folder still names its file. A card of the board it is pasted on is left out.
- Cutting more than a paste takes, ten thousand elements, is refused before anything is deleted. The elements were deleted and the paste was refused.
- An export waits, for at most ten seconds, for the pictures it draws and names those it could not draw, in a notice and in the answer an agent reads. It drew empty boxes and said nothing, and one picture that could not be read took the others out of a PDF.
- A picture whose data cannot be read is an empty box in a PNG, an SVG and an agent's preview, as in a PDF, and is named with the others an export could not draw. Its place was left blank and nothing said so.
- The panel of a selected file card says when its file was not found: moved, renamed or deleted. Nothing told a person that the card led nowhere.
- A card's caption of several lines is no longer cut off at the page's edge in an export.
- A text box opened by a double-click or the Text tool has the keys as soon as it shows: letters typed at once went missing, and "Ideas" could be stored as "as".
- Text is drawn as bars only where its letters are too small on screen to read. Every text was bars below 50% zoom, so a board shown whole looked as if its text had not loaded.
- `board_check` names the characters no font of the kit has (an emoji, Arabic, Hindi) as `board.missing-glyphs`: a preview or an export shows an empty box for each, and nothing said so. What a frame's title or a card's line cuts off with an ellipsis is not drawn, so it is not named.
- `board_check` gives a `fix` only where it runs as it is. A node without a label and a connector end whose element is gone have none any more: their commands lacked the value only the author can give, and were refused. The message says which command takes it.
- `board_check` gives no `fix` where a lock would refuse it: `layout.stack` for two overlapping nodes or texts when the one it moves is locked, `frame.fit` when the frame is. The message says what is locked.
- A Markdown task list is drawn with □ and ✓, which the kit's fonts have: an export showed the same empty box for a task done and one to do.
- Agents move and delete comments too: a thread with all of its comments, or one comment. A comment is written as its caller: an agent gives no `author`, `name` or `created`.
- An undo back to what the file holds leaves nothing unsaved, another person's too. A failed agent call that was taken back left the board unsaved, and the agent's earlier steps could not be undone.
- The minimap and a thumbnail show an empty box for a picture that cannot be read, as an export does. Its place was blank.
- The fonts the kit brings are all installed with it, so a board set in serif, in monospace or in Chinese looks right without a network; the editor still reads a font only when a board needs it.

## 0.2.2026122601

- The editor loads only the fonts a board's text needs: Inter for a board in Latin letters, and Droid Sans Fallback and Nanum Gothic once a board has Chinese, Japanese or Korean text. Every board loaded Droid Sans Fallback (3.8 MB) before. A diagram or a mind map waits for the font of its labels, so its boxes are as wide as they are drawn.
- A host's steps through the tools (`origin: "system"`) take the parameters and ids `board_commands` lists, on a file that is open too, and answer the same ids. The kit read them as its editor's own calls and refused what the guide shows, such as `element.add`.
- The summary of a board says what is in it (`2 pages, 14 elements`, or `empty`). It was the size of the picture.

## 0.2.8

- `kit.json` claims conformance level `agent-ready`: the expected preview in `conformance/expected/` is the one `board_inspect` answers.
- A `.kboard` whose content is a host's snapshot (it has a `version`) is refused as damaged.
- `board_check` and `board_inspect` tell a stored value the schema does not allow (`board.invalid-value`); a tool call with an argument the tool does not have is refused.
- A `fix` `board_check` gives runs as it is: two overlapping flow nodes or texts are put one after the other (`layout.stack`). A node with no connector, a label that does not fit, a card or picture whose file is gone and a connector that crosses a node have no `fix` any more, since what to do is the author's to choose: the message or the guide says it. Before, their fixes were commands without the parameters they need.
- `board_export` takes `options.frame` as the reads answer it (`shape:…`), and only so; it took the id without its type.
- What `file.render` answers to the agent tools names what it drew as the reads do (`page:…`, `shape:…`); the types were missing.
- A change to an element of another page is no longer drawn on the page shown.
- Korean text is drawn with real glyphs, in the editor and in exports and previews: the kit carries Nanum Gothic, given to the engine once a board's text has a character Inter and Droid Sans Fallback lack. Every syllable was an empty box in an export.

## 0.2.7

- A card's target names the host's `fileId` (a hint within that host; the path decides), not the target's `docId`: `CardTarget.docId` is now `fileId`, with no alias, and `card.add` stores no document id of a board it points at. The `board.card-target-changed` check and its fixture are gone, since nothing is left to compare.
- A comment keeps the people it mentions: the `Comment` type has the shared `mentions` field (KitCommon CM-C13).
- The comment commands apply the one permission rule by the person's role (KitCommon CM-C12, `KitSession::comment_caller`).

## 0.2.6

- Changes since 0.2.5.

## 0.2.5

- Changes since 0.2.4.

## 0.2.4

- Changes since 0.2.3.

## 0.2.3

- Comment navigation resolves the current anchor and cycles through open threads with a surviving location.
- The manifest declares KHP 202612. The document format is unchanged.
- In Simplified Chinese, Board now tells you in Chinese when a collaborator deletes the object you are editing.

## 0.2.2

- The editor uses Kition SDK 0.2.2. Agents use the same commands and data types in the editor and in headless sessions.

## 0.2.0

- Version 0.2.0: Kition's vocabulary unification is an incompatible change, so every Kition
  package moves from 0.1.x to 0.2.0 together. Protocol and format versions stay 1.

## 0.1.0

- The first public version of Kition Board.

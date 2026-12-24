import type { KitModuleManifest } from '@kition/sdk/editor'

/** The commands that write only comment threads (kit.json `collaboration.comments.commands`): a commenter runs them. */
export const COMMENT_COMMANDS = ['comment.add', 'comment.reply', 'comment.edit', 'comment.resolve', 'comment.move', 'comment.delete'] as const

/**
 * The engine, from this package's own folder. Its fonts are the page's, files of the package's
 * `fonts/` folder (`scripts/build-engine.sh` copies them from kition-fonts): the engine names the
 * ones a board's text needs, and measures it with the faces the browser draws it in (`main.tsx`
 * names the same files). A board without Chinese or Korean loads Inter alone.
 */
export function engineManifest(): KitModuleManifest {
  return {
    kitId: 'kit.board',
    base: new URL('./engine/', document.baseURI).href,
    module: 'kition_board_kit',
    documentClass: 'BoardDocument',
    packageFonts: new URL('./fonts/', document.baseURI).href,
    commentCommands: COMMENT_COMMANDS,
    // The comment commands are kition-sdk's shared ones (kit.json `collaboration.comments.shared`):
    // the editor names a comment by its own `comment:…` id.
    sharedComments: true,
  }
}

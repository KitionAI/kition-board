import type { KitModuleManifest } from '@kition/sdk/editor'

/** The commands that write only comment threads (kit.json `collaboration.comments.commands`): a commenter runs them. */
export const COMMENT_COMMANDS = ['comment.add', 'comment.reply', 'comment.edit', 'comment.resolve', 'comment.move', 'comment.delete'] as const

/**
 * The engine, from this package's own folder. Its fonts are the page's: Inter first (Droid Sans
 * Fallback has no Latin letters), then Droid Sans Fallback for Chinese and Japanese, so the
 * engine measures text with the faces the browser draws it in (`main.tsx` names the same files).
 * Nanum Gothic, for Korean, is given to the engine once a board's text has a character the first two
 * lack (`lazyFonts`, the engine's `wantsFonts`), so other boards never load it.
 * `scripts/build-engine.sh` copies them from kition-fonts.
 */
export function engineManifest(): KitModuleManifest {
  return {
    kitId: 'kit.board',
    base: new URL('./engine/', document.baseURI).href,
    module: 'kition_board_kit',
    documentClass: 'BoardDocument',
    fonts: [new URL('./fonts/Inter-Variable.ttf', document.baseURI).href, new URL('./fonts/DroidSansFallbackFull.ttf', document.baseURI).href],
    lazyFonts: [new URL('./fonts/NanumGothic-Regular.ttf', document.baseURI).href],
    commentCommands: COMMENT_COMMANDS,
    // The comment commands are kition-sdk's shared ones (kit.json `collaboration.comments.shared`):
    // the editor names a comment by its own `comment:…` id.
    sharedComments: true,
  }
}

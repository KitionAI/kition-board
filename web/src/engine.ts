import type { KitModuleManifest, PageFont } from '@kition/base/editor'

/** The commands that write only comment threads (kit.json `collaboration.comments.commands`): a commenter runs them. */
export const COMMENT_COMMANDS = ['comment.add', 'comment.reply', 'comment.edit', 'comment.resolve', 'comment.move', 'comment.delete'] as const

/**
 * The engine, from this package's own folder. Its fonts are the page's, files the kit brings
 * (`resources.lock.json`): the engine names the ones a board's text needs, and measures it with the
 * faces the browser draws it in (`FONTS`). A board without Chinese, Korean, serif or monospace text
 * reads Inter alone.
 */
export function engineManifest(): KitModuleManifest {
  return {
    kitId: 'kit.board',
    base: new URL('./engine/', document.baseURI).href,
    module: 'kition_board_kit',
    documentClass: 'BoardDocument',
    commentCommands: COMMENT_COMMANDS,
    // The comment commands are kition-sdk's shared ones (kit.json `collaboration.comments.shared`):
    // the editor names a comment by its own `comment:…` id.
    sharedComments: true,
  }
}

/** The faces the engine measures with, for the browser: the fragments name these families, so it draws the advances the engine laid out. */
export const FONTS: PageFont[] = [
  { path: 'fonts/inter/Inter-Variable.ttf', fontFamily: 'Inter', descriptors: { weight: '100 900' } },
  { path: 'fonts/droid-sans-fallback/DroidSansFallbackFull.ttf', fontFamily: 'Droid Sans Fallback' },
  { path: 'fonts/nanum-gothic/NanumGothic-Regular.ttf', fontFamily: 'NanumGothic' },
  { path: 'fonts/lora/Lora-Variable.ttf', fontFamily: 'Lora', descriptors: { weight: '400 700' } },
  { path: 'fonts/jetbrains-mono/JetBrainsMono-Variable.ttf', fontFamily: 'JetBrains Mono', descriptors: { weight: '100 800' } },
]

import { isMac, type KitShortcutRow, type Strings } from '@kition/base/editor'

/** Board's canvas and text gestures. The frame supplies rows for the engine's live command bindings. */
const GROUPS: ReadonlyArray<{ title: string; rows: ReadonlyArray<{ keys: readonly string[]; does: string }> }> = [
  {
    title: 'keysTools',
    rows: [
      { keys: ['V'], does: 'toolSelect' },
      { keys: ['H'], does: 'toolHand' },
      { keys: ['R'], does: 'keysShape' },
      { keys: ['N'], does: 'toolNote' },
      { keys: ['M'], does: 'toolMindMap' },
      { keys: ['T'], does: 'toolText' },
      { keys: ['A'], does: 'toolConnector' },
      { keys: ['P'], does: 'toolPen' },
      { keys: ['L'], does: 'toolHighlight' },
      { keys: ['E'], does: 'toolEraser' },
      { keys: ['F'], does: 'toolFrame' },
      { keys: ['Q'], does: 'toolLock' },
      { keys: ['Esc'], does: 'keysEscape' },
    ],
  },
  {
    title: 'keysEdit',
    rows: [
      { keys: ['Mod', 'C'], does: 'commonCopy' },
      { keys: ['Mod', 'X'], does: 'commonCut' },
      { keys: ['Mod', 'V'], does: 'commonPaste' },
      { keys: ['Mod', 'A'], does: 'menuSelectAll' },
      { keys: ['←', '↑', '→', '↓'], does: 'keysNudge' },
      { keys: ['Shift', '←'], does: 'keysNudgeFar' },
      { keys: ['Alt', 'Drag'], does: 'keysDragCopy' },
      { keys: ['Mod', 'Drag'], does: 'keysDragNoSnap' },
      { keys: ['Shift', 'Drag'], does: 'keysDragAxis' },
    ],
  },
  {
    title: 'keysText',
    rows: [
      { keys: ['Aa'], does: 'keysTypeToEdit' },
      { keys: ['Enter'], does: 'keysEditText' },
      { keys: ['Shift', 'Enter'], does: 'keysNewLine' },
      { keys: ['Esc'], does: 'keysCommitText' },
      { keys: ['Mod', 'B'], does: 'markBold' },
      { keys: ['Mod', 'I'], does: 'markItalic' },
      { keys: ['Mod', 'K'], does: 'markLink' },
      { keys: ['Tab'], does: 'mindAddChild' },
      { keys: ['Enter'], does: 'mindAddSibling' },
      { keys: ['←', '↑', '→', '↓'], does: 'keysMindWalk' },
      { keys: ['Space'], does: 'keysMindFold' },
      { keys: ['Delete'], does: 'keysMindDelete' },
    ],
  },
  {
    title: 'keysView',
    rows: [
      { keys: ['Space'], does: 'keysPan' },
      { keys: ['Mod', 'Wheel'], does: 'keysZoom' },
      { keys: ['Shift', '0'], does: 'keysZoom100' },
      { keys: ['Shift', '1'], does: 'keysFitAll' },
      { keys: ['Shift', '2'], does: 'keysFitSelection' },
      { keys: ['?'], does: 'keysShortcuts' },
    ],
  },
]

export function boardShortcuts(t: Strings): KitShortcutRow[] {
  const mac = isMac()
  const caps: Record<string, string> = { Mod: mac ? '⌘' : 'Ctrl', Shift: mac ? '⇧' : 'Shift', Alt: mac ? '⌥' : 'Alt', Wheel: t('keysWheel'), Drag: t('keysDrag') }
  return GROUPS.flatMap((group) =>
    group.rows.map((row) => ({
      group: t(group.title),
      label: t(row.does),
      keys: row.keys.map((key) => caps[key] ?? key),
    })),
  )
}

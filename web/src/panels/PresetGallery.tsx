/**
 * Presets: the six starting structures of the engine's `diagram.addPreset` (a mind map, a flow
 * chart, a roadmap, a kanban board, a retrospective and a storyboard), placed in the middle of the
 * view, one undo step.
 *
 * Ported from the gallery of Kition's earlier board editor (`packages/board-editor`). The cards are Tessera's `Gallery` (`cell="card"`), each a button that
 * places its preset.
 */
import { CalendarRangeIcon as CalendarRange, ClipboardListIcon as ClipboardList, Columns3Icon as Columns3, GitBranchIcon as GitBranch, NetworkIcon as Network, PresentationIcon as Presentation, type IconComponent } from '@kition/tessera/icons/react'
import { Button, Dialog, ICON_STROKE, useKitEditor } from '@kition/sdk/editor'
import { Gallery } from '@kition/tessera/ui'

export const PRESETS: ReadonlyArray<{ id: string; icon: IconComponent }> = [
  { id: 'mindmap', icon: Network },
  { id: 'flowchart', icon: GitBranch },
  { id: 'roadmap', icon: CalendarRange },
  { id: 'kanban', icon: Columns3 },
  { id: 'retrospective', icon: ClipboardList },
  { id: 'storyboard', icon: Presentation },
]

export function PresetGallery({ onPick, onClose }: { onPick: (preset: string) => void; onClose: () => void }) {
  const { t } = useKitEditor()
  return (
    <Dialog
      title={t('presets')}
      onClose={onClose}
      testId="board-presets"
      actions={
        <Button variant="ghost" onClick={onClose}>
          {t('cancel')}
        </Button>
      }
    >
      <p className="kui-muted board-presets-hint">{t('presetsHint')}</p>
      <Gallery
        label={t('presets')}
        className="board-presets"
        cell="card"
        cellRole="button"
        columns={2}
        cellSize={{ width: 260, height: 'auto' }}
        gap={8}
        tooltip="none"
        items={PRESETS.map(({ id, icon: Icon }) => ({
          key: id,
          label: t(`preset.${id}`),
          preview: <Icon size={20} strokeWidth={ICON_STROKE} aria-hidden="true" />,
          body: (
            <>
              <span className="board-preset-name">{t(`preset.${id}`)}</span>
              <span className="kui-muted">{t(`preset.${id}.about`)}</span>
            </>
          ),
          testId: `board-preset-${id}`,
        }))}
        onPick={(id) => onPick(id)}
      />
    </Dialog>
  )
}

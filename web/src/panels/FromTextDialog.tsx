/**
 * Insert › From text…: the text on the left (a Markdown
 * outline for a mind map, or a Mermaid flowchart for a flow chart, each with a small example), the
 * live preview on the right, Insert (Cmd/Ctrl+Enter). The preview is the engine's
 * `diagram.getPreview`: the import's own reader and writer on a scratch board, drawn by the engine's
 * fragments, so it is what Insert (`diagram.import`) makes. It follows the text after a short pause;
 * a refusal shows its line and message over the last good preview, dimmed, and Insert waits until
 * the text reads again. Under the preview: what it makes, and how many lines had styling the import
 * leaves out (Mermaid's `classDef`, `style`, `linkStyle`, `class` and `:::` classes).
 */
import { useCallback, useEffect, useRef, useState } from 'react'
import { Button, Dialog, Segmented, Textarea, isMac, useKitEditor } from '@kition/base/editor'
import { counted } from '../strings'

export type TextFormat = 'outline' | 'mermaid'

/** What `diagram.getPreview` answers (`area`: what the import covers placed at the origin; `ignored`: the lines whose styling it left out). */
export type TextPreview = { svg: string; area: { x: number; y: number; width: number; height: number }; nodes: number; edges: number; frames: number; ignored: number }

/** How long the preview waits after the last keystroke. */
const PAUSE_MS = 250

const message = (error: unknown) => (error instanceof Error ? error.message : String(error)).replace(/^invalid-params:\s*/, '')

export function FromTextDialog({
  preview,
  onInsert,
  onClose,
}: {
  preview: (format: TextFormat, text: string) => Promise<TextPreview>
  onInsert: (format: TextFormat, text: string) => Promise<void>
  onClose: () => void
}) {
  const { t, host } = useKitEditor()
  const locale = host.init.locale
  const [format, setFormat] = useState<TextFormat>('outline')
  // Each format keeps its own text while the other is shown.
  const [texts, setTexts] = useState<Record<TextFormat, string>>(() => ({ outline: t('fromTextExampleOutline'), mermaid: t('fromTextExampleMermaid') }))
  const text = texts[format]
  const [shown, setShown] = useState<TextPreview | null>(null)
  const [error, setError] = useState<string | null>(null)
  // The text the preview (or the error) answers, so Insert never runs on a text not yet read.
  const [read, setRead] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const asked = useRef(0)
  const source = useRef<HTMLTextAreaElement>(null)
  const key = `${format}\n${text}`

  useEffect(() => {
    const ticket = ++asked.current
    const timer = window.setTimeout(() => {
      preview(format, text).then(
        (answer) => {
          if (ticket !== asked.current) return
          setShown(answer)
          setError(null)
          setRead(key)
        },
        (failure: unknown) => {
          if (ticket !== asked.current) return
          setError(message(failure))
          setRead(key)
        },
      )
    }, PAUSE_MS)
    return () => window.clearTimeout(timer)
  }, [format, key, preview, text])

  useEffect(() => {
    source.current?.focus()
  }, [format])

  const ready = read === key && error == null && shown != null && text.trim() !== '' && !busy
  const insert = useCallback(async () => {
    if (!ready) return
    setBusy(true)
    try {
      await onInsert(format, text)
    } catch (failure) {
      setError(message(failure))
    } finally {
      setBusy(false)
    }
  }, [format, onInsert, ready, text])

  const line = error?.match(/^line (\d+):/)?.[1] ?? null
  return (
    <Dialog
      title={t('fromText')}
      onClose={onClose}
      testId="board-ttd"
      actions={
        <>
          <span className="kui-muted board-ttd-shortcut">{t('fromTextShortcut', { key: isMac() ? '⌘' : 'Ctrl' })}</span>
          <Button variant="ghost" onClick={onClose}>
            {t('cancel')}
          </Button>
          <Button variant="primary" disabled={!ready} onClick={() => void insert()} data-testid="board-ttd-insert">
            {t('fromTextInsert')}
          </Button>
        </>
      }
    >
      <div className="board-ttd">
        <p className="kui-muted board-ttd-hint">{t(format === 'outline' ? 'fromTextHintOutline' : 'fromTextHintMermaid')}</p>
        <div className="board-ttd-panes">
          <div className="board-ttd-source">
            <Segmented<TextFormat>
              label={t('fromTextFormat')}
              value={format}
              segments={[
                { value: 'outline', label: t('fromTextOutline') },
                { value: 'mermaid', label: t('fromTextMermaid') },
              ]}
              onChange={setFormat}
              testId="board-ttd-format"
            />
            <Textarea
              ref={source}
              className="board-ttd-text"
              aria-label={t('fromTextSource')}
              spellCheck={false}
              value={text}
              invalid={error != null}
              onChange={(event) => {
                const value = event.target.value
                setTexts((now) => ({ ...now, [format]: value }))
              }}
              onKeyDown={(event) => {
                if (event.key === 'Enter' && (event.metaKey || event.ctrlKey) && !event.nativeEvent.isComposing) {
                  event.preventDefault()
                  void insert()
                }
              }}
              data-testid="board-ttd-source"
            />
          </div>
          <div className="board-ttd-output">
            <div className="board-ttd-preview" data-testid="board-ttd-preview" data-state={error ? 'error' : shown ? 'shown' : 'empty'} aria-label={t('fromTextPreview')}>
              {shown ? <div className={error ? 'board-ttd-svg board-ttd-dimmed' : 'board-ttd-svg'} data-testid="board-ttd-svg" dangerouslySetInnerHTML={{ __html: shown.svg }} /> : null}
              {error ? (
                <div className="board-ttd-error" role="alert" data-testid="board-ttd-error" data-line={line ?? ''}>
                  {error}
                </div>
              ) : null}
            </div>
            <span className="kui-muted board-ttd-counts" data-testid="board-ttd-counts">
              {shown && !error
                ? [
                    counted(t, locale, 'fromTextBoxes', shown.nodes),
                    counted(t, locale, 'fromTextConnectors', shown.edges),
                    ...(shown.frames ? [counted(t, locale, 'fromTextFrames', shown.frames)] : []),
                  ].join(' · ')
                : ''}
            </span>
            {shown && !error && shown.ignored > 0 ? (
              <span className="kui-muted board-ttd-ignored" data-testid="board-ttd-ignored">
                {counted(t, locale, 'fromTextIgnored', shown.ignored)}
              </span>
            ) : null}
          </div>
        </div>
      </div>
    </Dialog>
  )
}

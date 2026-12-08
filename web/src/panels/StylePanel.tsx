/**
 * The style panel: fill, line, text, connector ends and opacity, for the selection or, while a
 * drawing tool is active, for what it draws next. Its first line says which: the selection's count
 * and kind ("1 shape", "3 elements"), or what the tool makes next ("New shapes use these styles").
 * Only the sections the context takes are shown, in the context's order (`SECTIONS`), and in each
 * only the fields the elements take; each one's value is the engine's (`element.getStyle`: what is
 * set, else the kind's default; none when the elements differ). A change to the selection is one
 * `element.style` (one undo step); opacity and text size are sent when the slider or field is let go.
 * When every selected element is a plain or flow-chart shape, a Shape row changes their `shapeType`
 * to any of the library's shapes, in its groups (`shape.previews`, the answer the board asked for
 * once): one `element.set` per shape, so box, label, style and bound connectors stay, and the
 * connectors' ends move to the new outline in the same command (design note 1.4).
 *
 * Every labelled row is the same: a 72px label column and the control filling the rest. The
 * controls are Tessera's (`ColorGrid` with a `SwatchButton` opening a `ColorPicker` as its last
 * cell, `Segmented`, `Slider`, `NumberField`, `Select`); the swatches' colours come from the
 * engine's palette. The layout is app.css's "style panel" block.
 *
 * Ported from Kition's `packages/board-editor/src/components/WhiteboardStylePanel.tsx`.
 */
import { useEffect, useState, type ReactNode } from 'react'
import { BanIcon as Ban, CornerDownRightIcon as CornerDownRight, DashDashedIcon as DashDashed, DashDottedIcon as DashDotted, DashSolidIcon as DashSolid, Grid3x3Icon as Grid3X3, MinusIcon as Minus, MoveUpRightIcon as MoveUpRight, PlusIcon as Plus, SplineIcon as Spline, SquareIcon as Square, SunMediumIcon as SunMedium, TextAlignCenterIcon as TextAlignCenter, TextAlignEndIcon as TextAlignEnd, TextAlignStartIcon as TextAlignStart } from '@kition/tessera/icons/react'
import { ColorGrid, ColorPicker, IconButton, NumberField, PanelSection, Popover, PopoverContent, PopoverTrigger, Segmented, Select, parseHex, rgbToHex, useKitEditor, type RGB, type Segment } from '@kition/sdk/editor'
import { Slider, SwatchButton } from '@kition/tessera/ui'
import type { Kind } from '../board/model'
import { ARROWHEADS, CONNECTOR_TYPES, DASH_STYLES, FONT_FAMILIES, STROKE_SIZES, type Style, type StyleAnswer, type StyleField, type StyleValue, type Swatch, readStyleAnswer } from '../board/style'

/** What the panel styles: the selected elements, or the next element a tool draws (`defaults`). */
export type StyleTarget = { ids: readonly string[] } | { kind: Kind; shapeStyle?: string; defaults: Style }

/**
 * What the panel is for, which picks its sections and their order: shapes, sticky notes, connectors,
 * text, pen or highlighter strokes, or anything else (several kinds, frames, cards, pictures).
 */
export type StyleContext = 'shape' | 'note' | 'connector' | 'text' | 'stroke' | 'other'

/**
 * The Shape row's state: the library's groups (each a group id and its shapeType values, in the
 * library's order) and the selected shapes' common shapeType (`null` when they differ).
 */
export type ShapeChoice = { groups: readonly { id: string; shapes: readonly string[] }[]; value: string | null }

type Section = 'fill' | 'line' | 'text' | 'opacity'

/** Each context's sections, in order; a section shows only when the target takes one of its fields. */
const SECTIONS: Record<StyleContext, readonly Section[]> = {
  shape: ['fill', 'line', 'text', 'opacity'],
  note: ['fill', 'text'],
  connector: ['line', 'text', 'opacity'],
  text: ['text', 'fill', 'opacity'],
  stroke: ['line', 'opacity'],
  other: ['fill', 'line', 'text', 'opacity'],
}

const FILL_ICONS = { none: Ban, solid: Square, semi: SunMedium, pattern: Grid3X3 } as const
const DASH_ICONS = { solid: DashSolid, dashed: DashDashed, dotted: DashDotted } as const
const ALIGN_ICONS = { left: TextAlignStart, center: TextAlignCenter, right: TextAlignEnd } as const
const ROUTE_ICONS = { straight: MoveUpRight, elbow: CornerDownRight, curved: Spline } as const

const key = (target: StyleTarget) => ('ids' in target ? `ids:${target.ids.join(',')}` : `kind:${target.kind}:${target.shapeStyle ?? ''}`)

/** A labelled row: the label in the 72px column, the control filling the rest. */
function Row({ label, children, testId }: { label: string; children: ReactNode; testId?: string }) {
  return (
    <div className="board-style-row" data-testid={testId}>
      <span className="board-style-label">{label}</span>
      <div className="board-style-control">{children}</div>
    </div>
  )
}

/** The colour wheel's sample: the swatch that opens a colour of one's own (a drawing, not a colour of the board). */
const RAINBOW = 'conic-gradient(var(--kit-danger), var(--kui-warning), var(--kui-success), var(--kit-primary), var(--kit-danger))'

/**
 * A colour of one's own for a colour field, the swatch grid's last cell: a `SwatchButton` (the
 * custom colour while one is set) opening Tessera's `ColorPicker`. A drag or a typed hex previews in
 * the picker and is sent once it ends (one `element.style`, one undo step).
 */
function CustomColor({ field, value, onPick }: { field: StyleField; value: StyleValue | null | undefined; onPick: (value: string) => void }) {
  const { t } = useKitEditor()
  const custom = typeof value === 'string' && value.startsWith('#') ? value : null
  const [shown, setShown] = useState<RGB | null>(null)
  const rgb = shown ?? parseHex(custom ?? '#5645d4') ?? [86, 69, 212]
  return (
    <Popover onOpenChange={() => setShown(null)}>
      <PopoverTrigger asChild>
        <SwatchButton className="board-swatch-custom" color={custom} paint={custom ? undefined : RAINBOW} size="2xs" pressed={custom != null} aria-label={t('customColor')} title={t('customColor')} data-testid={`board-style-${field}-custom`} />
      </PopoverTrigger>
      <PopoverContent align="start" className="board-custom-color">
        <ColorPicker
          value={rgb}
          onChange={(next, final) => {
            setShown(next)
            if (final) onPick(rgbToHex(next))
          }}
          testId={`board-style-${field}-picker`}
        />
      </PopoverContent>
    </Popover>
  )
}

/** The palette's swatches of one colour field (Tessera's `ColorGrid`) in a fixed grid, the custom colour last. */
/** The short label of each line weight. */
const SIZE_LABELS: Record<(typeof STROKE_SIZES)[number], string> = { small: 'S', medium: 'M', large: 'L', extraLarge: 'XL' }

function Swatches({ field, role, value, palette, onPick, label }: { field: StyleField; role: 'stroke' | 'fill'; value: StyleValue | null | undefined; palette: readonly Swatch[]; onPick: (value: string) => void; label: string }) {
  const { t } = useKitEditor()
  return (
    <div className="board-swatches" role="group" aria-label={label} data-testid={`board-style-${field}`}>
      <ColorGrid
        // The token's colour in the host's scheme (app.css's --kb-* properties), the engine's light one behind it.
        colors={palette.map((swatch) => ({ color: `var(--kb-${role}-${swatch.token}, ${role === 'stroke' ? swatch.stroke : swatch.fill})`, value: swatch.token, label: t(`color.${swatch.token}`), testId: `board-style-${field}-${swatch.token}` }))}
        selected={typeof value === 'string' ? value : null}
        swatchSize={24}
        onPick={(token) => onPick(String(token))}
      />
      <CustomColor field={field} value={value} onPick={onPick} />
    </div>
  )
}

/** A number field with steppers (Tessera's `NumberField`, its box alone; the row's label names it). */
function SteppedNumber({ label, value, min, max, onChange, testId }: { label: string; value: number; min: number; max: number; onChange: (next: number, final: boolean) => void; testId: string }) {
  const { t } = useKitEditor()
  const step = (by: number) => onChange(Math.min(max, Math.max(min, Math.round(value) + by)), true)
  return (
    <div className="board-style-stepper">
      <IconButton icon={Minus} label={t('styleSmaller')} size="2xs" disabled={value <= min} onClick={() => step(-1)} data-testid={`${testId}-down`} />
      <NumberField label={label} lead={false} value={value} min={min} max={max} step={1} width="100%" size="xs" onChange={onChange} testId={testId} />
      <IconButton icon={Plus} label={t('styleLarger')} size="2xs" disabled={value >= max} onClick={() => step(1)} data-testid={`${testId}-up`} />
    </div>
  )
}

/** The panel's first line: what it styles (the selection's count and kind, or what a tool draws next). */
function Heading({ text }: { text: string }) {
  return (
    <div className="board-style-heading" data-testid="board-style-heading">
      {text}
    </div>
  )
}

export function StylePanel({ target, context, heading, onApply, shape, onShape }: { target: StyleTarget | null; context: StyleContext; heading: string; onApply: (style: Style) => void; shape?: ShapeChoice | null; onShape?: (shape: string) => void }) {
  const { t, query, session } = useKitEditor()
  const revision = (session as { change?: { revision?: number } }).change?.revision ?? 0
  const [answer, setAnswer] = useState<{ key: string; value: StyleAnswer } | null>(null)
  const targetKey = target ? key(target) : null
  // The engine's view of the target, again after every change of the board.
  useEffect(() => {
    if (!target || !targetKey) return undefined
    let current = true
    const params = 'ids' in target ? { ids: [...target.ids] } : { kind: target.kind, ...(target.shapeStyle ? { shapeStyle: target.shapeStyle } : {}) }
    void query<unknown>('element.getStyle', params).then((raw) => {
      const value = readStyleAnswer(raw)
      if (current && value) setAnswer({ key: targetKey, value })
    })
    return () => {
      current = false
    }
    // `target` is read through its key.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [query, revision, targetKey])
  const known = answer && answer.key === targetKey ? answer.value : null
  const [opacity, setOpacity] = useState<number | null>(null)
  const [fontSize, setFontSize] = useState<number | null>(null)
  useEffect(() => {
    setOpacity(null)
    setFontSize(null)
  }, [targetKey, revision])

  if (!target) {
    return (
      <div className="board-style" data-testid="board-style-empty">
        <Heading text={heading} />
      </div>
    )
  }
  if (!known) return null
  const defaults = 'ids' in target ? null : target.defaults
  const value = (field: StyleField) => (defaults && defaults[field] != null ? defaults[field] : known.style[field])
  const has = (field: StyleField) => known.fields.includes(field)
  const set = (field: StyleField, next: StyleValue) => onApply({ [field]: next })
  const segments = <V extends string>(values: readonly V[], icons: Record<V, Segment<V>['icon']>, prefix: string): Segment<V>[] => values.map((item) => ({ value: item, icon: icons[item], label: t(`${prefix}.${item}`) }))
  const opacityShown = opacity ?? Math.round(Number(value('opacity') ?? 1) * 100)
  const fontShown = fontSize ?? Number(value('fontSize') ?? 16)
  const setOpacityTo = (next: number, final: boolean) => {
    setOpacity(next)
    if (final) set('opacity', Math.round(next) / 100)
  }
  // Text takes its colour from `strokeColor`: in a text context the swatches are the Text section's.
  const textColour = context === 'text' && has('strokeColor')
  const swatches = (field: 'strokeColor' | 'fillColor', label: string) => <Swatches field={field} role={field === 'fillColor' ? 'fill' : 'stroke'} value={value(field)} palette={known.palette} onPick={(color) => set(field, color)} label={label} />

  const sections: Record<Section, ReactNode> = {
    fill: has('fillColor') ? (
      <PanelSection key="fill" title={t('styleFill')} testId="board-style-fill">
        {swatches('fillColor', t('styleFill'))}
        {has('fillStyle') ? (
          <Row label={t('styleFillStyle')}>
            <Segmented label={t('styleFillStyle')} value={String(value('fillStyle') ?? '')} segments={segments(['none', 'solid', 'semi', 'pattern'] as const, FILL_ICONS, 'fillStyle')} size="2xs" fill onChange={(next) => set('fillStyle', next)} testId="board-style-fillStyle" />
          </Row>
        ) : null}
      </PanelSection>
    ) : null,
    line:
      (has('strokeColor') && !textColour) || has('dashStyle') || has('strokeSize') || has('connectorType') || has('startArrowhead') ? (
        <PanelSection key="line" title={t('styleLine')} testId="board-style-line">
          {has('strokeColor') && !textColour ? swatches('strokeColor', t('styleStroke')) : null}
          {has('dashStyle') ? (
            <Row label={t('styleDash')}>
              <Segmented label={t('styleDash')} value={String(value('dashStyle') ?? '')} segments={segments(DASH_STYLES, DASH_ICONS, 'dashStyle')} size="2xs" fill onChange={(next) => set('dashStyle', next)} testId="board-style-dashStyle" />
            </Row>
          ) : null}
          {has('strokeSize') ? (
            <Row label={t('styleSize')}>
              <Segmented label={t('styleSize')} value={STROKE_SIZES.find((size) => size === value('strokeSize')) ?? null} segments={STROKE_SIZES.map((size) => ({ value: size, label: SIZE_LABELS[size] }))} size="2xs" fill onChange={(next) => set('strokeSize', next)} testId="board-style-strokeSize" />
            </Row>
          ) : null}
          {has('connectorType') ? (
            <Row label={t('styleRoute')}>
              <Segmented label={t('styleRoute')} value={String(value('connectorType') ?? '')} segments={segments(CONNECTOR_TYPES, ROUTE_ICONS, 'route')} size="2xs" fill onChange={(next) => set('connectorType', next)} testId="board-style-connectorType" />
            </Row>
          ) : null}
          {has('startArrowhead') ? (
            <Row label={t('styleStartArrowhead')}>
              <Select size="xs" width="100%" value={String(value('startArrowhead') ?? 'none')} aria-label={t('styleStartArrowhead')} onChange={(event) => set('startArrowhead', event.target.value)} data-testid="board-style-startArrowhead">
                {ARROWHEADS.map((head) => (
                  <option key={head} value={head}>
                    {t(`arrowhead.${head}`)}
                  </option>
                ))}
              </Select>
            </Row>
          ) : null}
          {has('endArrowhead') ? (
            <Row label={t('styleEndArrowhead')}>
              <Select size="xs" width="100%" value={String(value('endArrowhead') ?? 'arrow')} aria-label={t('styleEndArrowhead')} onChange={(event) => set('endArrowhead', event.target.value)} data-testid="board-style-endArrowhead">
                {ARROWHEADS.map((head) => (
                  <option key={head} value={head}>
                    {t(`arrowhead.${head}`)}
                  </option>
                ))}
              </Select>
            </Row>
          ) : null}
        </PanelSection>
      ) : null,
    text:
      has('fontSize') || has('fontFamily') || has('textAlign') ? (
        <PanelSection key="text" title={t('styleText')} testId="board-style-text">
          {textColour ? swatches('strokeColor', t('styleTextColor')) : null}
          {has('fontSize') ? (
            <Row label={t('styleFontSize')}>
              <SteppedNumber
                label={t('styleFontSize')}
                value={fontShown}
                min={6}
                max={400}
                onChange={(next, final) => {
                  setFontSize(next)
                  if (final) set('fontSize', Math.round(next))
                }}
                testId="board-style-fontSize"
              />
            </Row>
          ) : null}
          {has('fontFamily') ? (
            <Row label={t('styleFont')}>
              <Select size="xs" width="100%" value={String(value('fontFamily') ?? 'sans')} aria-label={t('styleFont')} onChange={(event) => set('fontFamily', event.target.value)} data-testid="board-style-fontFamily">
                {FONT_FAMILIES.map((family) => (
                  <option key={family} value={family}>
                    {t(`font.${family}`)}
                  </option>
                ))}
              </Select>
            </Row>
          ) : null}
          {has('textAlign') ? (
            <Row label={t('styleAlign')}>
              <Segmented label={t('styleAlign')} value={String(value('textAlign') ?? '')} segments={segments(['left', 'center', 'right'] as const, ALIGN_ICONS, 'align')} size="2xs" fill onChange={(next) => set('textAlign', next)} testId="board-style-textAlign" />
            </Row>
          ) : null}
        </PanelSection>
      ) : null,
    opacity: has('opacity') ? (
      <PanelSection key="opacity" title={t('styleOpacity')} testId="board-style-opacity-section">
        <div className="board-style-opacity">
          <Slider value={opacityShown} min={5} max={100} step={5} label={t('styleOpacity')} onChange={(next) => setOpacity(next)} onCommit={(next) => setOpacityTo(next, true)} testId="board-style-opacity-slider" />
          <NumberField label={t('styleOpacity')} lead={false} value={opacityShown} min={5} max={100} step={5} unit="%" width={64} size="xs" onChange={setOpacityTo} testId="board-style-opacity" />
        </div>
      </PanelSection>
    ) : null,
  }

  return (
    <div className="board-style" data-testid="board-style-panel" data-target={defaults ? 'defaults' : 'selection'} data-context={context}>
      <Heading text={heading} />
      {shape && onShape && !defaults ? (
        <div className="board-style-lead" data-testid="board-style-shape">
          <Row label={t('styleShape')}>
            <Select size="xs" width="100%" value={shape.value ?? ''} aria-label={t('styleShapeType')} onChange={(event) => event.target.value && onShape(event.target.value)} data-testid="board-style-shapeType">
              {shape.value == null ? (
                <option value="" disabled>
                  {t('styleMixed')}
                </option>
              ) : null}
              {shape.groups.map((group) => (
                <optgroup key={group.id} label={t(`shapeGroup.${group.id}`)} data-group={group.id}>
                  {group.shapes.map((item) => (
                    <option key={item} value={item}>
                      {t(`shape.${item}`)}
                    </option>
                  ))}
                </optgroup>
              ))}
            </Select>
          </Row>
        </div>
      ) : null}
      {SECTIONS[context].map((section) => sections[section])}
    </div>
  )
}

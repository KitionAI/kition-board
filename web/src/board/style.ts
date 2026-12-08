/**
 * Element styles as the editor offers them: the choices of each style field, which fields each
 * kind takes (the engine's `crates/engine/model/src/fields.rs`, for the styles the editor gives new
 * elements), and the engine's `element.getStyle` answer.
 *
 * Ported from Kition's `packages/board-editor/src/lib/whiteboardStyle.ts` (the token, fill, dash
 * and size lists, `DEFAULT_WHITEBOARD_STYLE`); the colours behind the tokens come from the engine.
 */
import type { Kind } from './model'

export type StyleValue = string | number
/** Style fields and their values (`element.style`'s `style`). */
export type Style = Partial<Record<StyleField, StyleValue>>

export const STYLE_FIELDS = [
  'strokeColor',
  'fillColor',
  'fillStyle',
  'dashStyle',
  'strokeSize',
  'opacity',
  'fontSize',
  'fontFamily',
  'textAlign',
  'connectorType',
  'startArrowhead',
  'endArrowhead',
] as const
export type StyleField = (typeof STYLE_FIELDS)[number]

export const FILL_STYLES = ['none', 'solid', 'semi', 'pattern'] as const
export const DASH_STYLES = ['solid', 'dashed', 'dotted'] as const
export const STROKE_SIZES = ['small', 'medium', 'large', 'extraLarge'] as const
/** A line weight in board units, as the engine draws it (`crates/render/scene/src/style.rs`, `stroke_width`; `medium` by default). */
export const STROKE_WIDTHS: Record<(typeof STROKE_SIZES)[number], number> = { small: 1.5, medium: 2.5, large: 4, extraLarge: 7 }
/** The width the engine draws `strokeSize` at. */
export const strokeWidth = (size: unknown): number => STROKE_WIDTHS[size as keyof typeof STROKE_WIDTHS] ?? STROKE_WIDTHS.medium
export const FONT_FAMILIES = ['sans', 'serif', 'mono'] as const
export const TEXT_ALIGNS = ['left', 'center', 'right'] as const
export const CONNECTOR_TYPES = ['straight', 'elbow', 'curved'] as const
export const ARROWHEADS = ['none', 'arrow', 'dot', 'triangle', 'triangleOpen', 'diamond', 'diamondOpen', 'circleOpen', 'bar'] as const

/** The style fields each kind takes (fields.rs `kind_fields`, style fields only). */
const USES: Record<Kind, readonly StyleField[]> = {
  shape: ['strokeColor', 'fillColor', 'fillStyle', 'dashStyle', 'strokeSize', 'opacity', 'fontSize', 'fontFamily', 'textAlign'],
  text: ['fontSize', 'fontFamily', 'textAlign', 'strokeColor', 'opacity'],
  stroke: ['strokeColor', 'strokeSize', 'opacity'],
  connector: ['connectorType', 'startArrowhead', 'endArrowhead', 'dashStyle', 'strokeSize', 'strokeColor', 'opacity'],
  image: ['opacity'],
  card: ['fillColor', 'strokeColor'],
  frame: ['fillColor', 'strokeColor'],
  group: [],
}

/** The fields of `style` an element of `kind` takes. */
export function styleFor(kind: Kind, style: Style): Style {
  const out: Style = {}
  for (const field of USES[kind]) if (style[field] != null) out[field] = style[field]
  return out
}

/** One colour token and the colours it stands for (from the engine). */
export type Swatch = { token: string; stroke: string; fill: string }

/** `element.getStyle`'s answer: the fields used, each one's value (`null`: the elements differ). */
export type StyleAnswer = { fields: StyleField[]; style: Partial<Record<StyleField, StyleValue | null>>; palette: Swatch[] }

/**
 * A stored colour is the shared `kdm.Color`: `{ preset: token }` for one of the board's named
 * colours (a theme restyles it) or `{ rgb: '#RRGGBB' }`. The editor names a colour by its token or
 * by `#rrggbb`; these go between the two at the engine's boundary.
 */
export type ColorValue = { preset: string } | { rgb: string }

const COLOR_FIELDS: ReadonlySet<string> = new Set(['strokeColor', 'fillColor'])

/** The editor's name of a stored colour: its token, or `#rrggbb`; `null` for anything else. */
export function colorName(value: unknown): string | null {
  if (!value || typeof value !== 'object') return null
  const color = value as Record<string, unknown>
  if (typeof color.preset === 'string') return color.preset
  if (typeof color.rgb === 'string') return color.rgb.toLowerCase()
  return null
}

/** The stored colour of an editor colour name (a token or `#rrggbb`). */
export function colorValue(name: string): ColorValue {
  return name.startsWith('#') ? { rgb: name.toUpperCase() } : { preset: name }
}

/** `style` as a command takes it: colour fields as colour objects. */
export function styleParams(style: Readonly<Record<string, unknown>>): Record<string, unknown> {
  const out: Record<string, unknown> = {}
  for (const [field, value] of Object.entries(style)) out[field] = COLOR_FIELDS.has(field) && typeof value === 'string' ? colorValue(value) : value
  return out
}

/** `element.getStyle`'s answer as the engine gives it, its colours named as the editor names them. */
export function readStyleAnswer(raw: unknown): StyleAnswer | null {
  if (!raw || typeof raw !== 'object') return null
  const answer = raw as { fields?: StyleField[]; style?: Record<string, unknown>; palette?: Array<Record<string, unknown>> }
  const style: Partial<Record<StyleField, StyleValue | null>> = {}
  for (const [field, value] of Object.entries(answer.style ?? {})) {
    style[field as StyleField] = COLOR_FIELDS.has(field) ? colorName(value) : (value as StyleValue | null)
  }
  const palette = (answer.palette ?? []).map((swatch) => ({
    token: colorName(swatch.color) ?? '',
    stroke: colorName(swatch.stroke) ?? '',
    fill: colorName(swatch.fill) ?? '',
  }))
  return { fields: answer.fields ?? [], style, palette }
}

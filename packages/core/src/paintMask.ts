/**
 * The CSS properties an inline paint sets: NitroUI's `style` prop of a view, and a text's own
 * props. They beat the view's CSS (as `style=""` does in a browser), so the engine leaves them to
 * NitroUI and paints only the rest.
 */
const STYLE: Record<string, string[]> = {
  background: ['background-color', 'background-image'],
  borderColor: ['border-top-color', 'border-right-color', 'border-bottom-color', 'border-left-color'],
  cornerRadius: ['border-top-left-radius', 'border-top-right-radius', 'border-bottom-right-radius', 'border-bottom-left-radius'],
  maskedCorners: ['border-top-left-radius', 'border-top-right-radius', 'border-bottom-right-radius', 'border-bottom-left-radius'],
  cornerCurve: ['corner-shape'],
  opacity: ['opacity'],
  translateX: ['transform', 'translate'],
  translateY: ['transform', 'translate'],
  translateZ: ['transform', 'translate'],
  scale: ['transform', 'scale'],
  scaleX: ['transform', 'scale'],
  scaleY: ['transform', 'scale'],
  scaleZ: ['transform', 'scale'],
  rotate: ['transform', 'rotate'],
  boxShadow: ['box-shadow'],
}

const TEXT: Record<string, string[]> = {
  color: ['color'],
  fontSize: ['font-size'],
  fontWeight: ['font-weight'],
  font: ['font-family'],
  textAlign: ['text-align'],
  lineHeight: ['line-height'],
  numberOfLines: ['line-clamp'],
  ellipsizeMode: ['text-overflow'],
}

const hasOwn = Object.prototype.hasOwnProperty

function collect(
  source: object | undefined,
  table: Record<string, string[]>,
  into: Set<string> | undefined,
): Set<string> | undefined {
  if (source == null) return into
  const record = source as Record<string, unknown>
  for (const key in record) {
    if (!hasOwn.call(record, key)) continue
    if (record[key] === undefined) continue
    const mapped = hasOwn.call(table, key) ? table[key] : undefined
    if (mapped === undefined) continue
    if (into === undefined) into = new Set<string>()
    for (let i = 0; i < mapped.length; i++) into.add(mapped[i]!)
  }
  return into
}

/** The CSS property names a view's `style` prop and a text's own props set, comma separated. */
export function paintMask(style: object | undefined, textProps?: object): string {
  if (style == null && textProps == null) return ''
  let names = collect(style, STYLE, undefined)
  names = collect(textProps, TEXT, names)
  return names === undefined ? '' : [...names].join(',')
}

/** Props of {@link Text} that contribute to its inline paint mask. */
export interface TextPaintProps {
  style?: object | undefined
  color?: unknown
  fontSize?: unknown
  fontWeight?: unknown
  font?: unknown
  textAlign?: unknown
  lineHeight?: unknown
  numberOfLines?: unknown
  ellipsizeMode?: unknown
}

/**
 * The CSS property names a `Text`'s `style` and text props set, comma separated.
 * Returns `''` with zero allocations when neither `style` nor any text prop is set.
 */
export function textPaintMask(props: TextPaintProps): string {
  const style = props.style
  if (style == null) {
    let single: string | undefined
    let out: string | undefined
    if (props.color !== undefined) single = 'color'
    if (props.fontSize !== undefined) {
      if (single === undefined) single = 'font-size'
      else out = (out ?? single) + ',font-size'
    }
    if (props.fontWeight !== undefined) {
      if (single === undefined) single = 'font-weight'
      else out = (out ?? single) + ',font-weight'
    }
    if (props.font !== undefined) {
      if (single === undefined) single = 'font-family'
      else out = (out ?? single) + ',font-family'
    }
    if (props.textAlign !== undefined) {
      if (single === undefined) single = 'text-align'
      else out = (out ?? single) + ',text-align'
    }
    if (props.lineHeight !== undefined) {
      if (single === undefined) single = 'line-height'
      else out = (out ?? single) + ',line-height'
    }
    if (props.numberOfLines !== undefined) {
      if (single === undefined) single = 'line-clamp'
      else out = (out ?? single) + ',line-clamp'
    }
    if (props.ellipsizeMode !== undefined) {
      if (single === undefined) single = 'text-overflow'
      else out = (out ?? single) + ',text-overflow'
    }
    return out ?? single ?? ''
  }
  let names = collect(style, STYLE, undefined)
  if (props.color !== undefined) (names ??= new Set()).add('color')
  if (props.fontSize !== undefined) (names ??= new Set()).add('font-size')
  if (props.fontWeight !== undefined) (names ??= new Set()).add('font-weight')
  if (props.font !== undefined) (names ??= new Set()).add('font-family')
  if (props.textAlign !== undefined) (names ??= new Set()).add('text-align')
  if (props.lineHeight !== undefined) (names ??= new Set()).add('line-height')
  if (props.numberOfLines !== undefined) (names ??= new Set()).add('line-clamp')
  if (props.ellipsizeMode !== undefined) (names ??= new Set()).add('text-overflow')
  return names === undefined ? '' : [...names].join(',')
}

/** The CSS property names an `Image`'s `style` and `resizeMode` props set, comma separated. */
export function imagePaintMask(style: (object & { filter?: unknown }) | undefined, resizeMode: unknown): string {
  if (style == null) return resizeMode !== undefined ? 'object-fit' : ''
  let names = collect(style, STYLE, undefined)
  if (resizeMode !== undefined) (names ??= new Set()).add('object-fit')
  if (style.filter !== undefined) (names ??= new Set()).add('filter')
  return names === undefined ? '' : [...names].join(',')
}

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

function collect(source: object | undefined, table: Record<string, string[]>, into: Set<string>): void {
  if (source == null) return
  for (const [key, value] of Object.entries(source)) {
    if (value === undefined) continue
    for (const name of table[key] ?? []) into.add(name)
  }
}

/** The CSS property names a view's `style` prop and a text's own props set, comma separated. */
export function paintMask(style: object | undefined, textProps?: object): string {
  const names = new Set<string>()
  collect(style, STYLE, names)
  collect(textProps, TEXT, names)
  return [...names].join(',')
}

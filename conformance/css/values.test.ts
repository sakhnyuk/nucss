// The value model of the paint checks: `bun test values.test.ts` in conformance/css.
import { expect, test } from 'bun:test'
import { compose, differences, encoded, fromBrowser, fromEngine, fromNative, nativelyRead, parseColor, snappedFrame, type BrowserNode, type Color, type NativeView } from './values'

const node = (style: Record<string, string>, extra: Partial<BrowserNode> = {}): BrowserNode => ({ style, width: 120, height: 80, text: false, ...extra })
const close = (a: number[], b: number[], tolerance: number) => a.every((x, i) => Math.abs(x - b[i]) <= tolerance)

test('computed colours of every form Chrome writes become one colour', () => {
  const srgb = (text: string) => encoded(parseColor(text) as Color, 'srgb').map((c) => Math.round(c * 255))
  expect(srgb('rgb(251, 44, 54)')).toEqual([251, 44, 54])
  expect(srgb('rgba(0, 0, 0, 0.1)')).toEqual([0, 0, 0])
  expect(parseColor('rgba(0, 0, 0, 0.1)')?.alpha).toBeCloseTo(0.1)
  // Tailwind's red-500; outside sRGB, so it is clipped there, and exact in Display P3.
  expect(srgb('oklch(0.637 0.237 25.331)')).toEqual([251, 44, 54])
  expect(srgb('color(srgb 0.5 0.25 1 / 0.5)')).toEqual([128, 64, 255])
  expect(srgb('oklab(0.637 0.214213 0.1014 / 0.5)')).toEqual([251, 44, 54])
  expect(srgb('color(display-p3 1 0 0)')).toEqual([255, 0, 0])
  expect(close(encoded(parseColor('color(display-p3 0.9 0.2 0.3)') as Color, 'p3'), [0.9, 0.2, 0.3], 1e-6)).toBe(true)
  expect(srgb('lab(50 0 0)')).toEqual([119, 119, 119])
  expect(parseColor('transparent')?.alpha).toBe(0)
  expect(parseColor('color-mix(in oklab, currentcolor 50%, transparent)')).toBeUndefined()
})

test('the transform properties compose into one matrix, percentages on the box', () => {
  // Chrome 158, an element 195 x 10: translate 50% 10px; rotate 45deg; scale 1.5; transform skewX(10deg).
  const values = fromBrowser(node({ translate: '50% 10px', rotate: '45deg', scale: '1.5', transform: 'matrix(1, 0, 0.176327, 1, 0, 0)' }, { width: 195, height: 10 }))
  const expected = compose([['translate', 97.5, 10, 0], ['rotate', 0, 0, 1, 45], ['scale', 1.5, 1.5, 1], ['skew', 10, 0]])
  expect(values.transform?.kind).toBe('matrix')
  expect(close((values.transform as { m: number[] }).m, expected, 1e-5)).toBe(true)
  // cos 45° · 1.5 in the first column, the translation in the last.
  expect(expected[0]).toBeCloseTo(1.06066, 4)
  expect(expected.slice(12, 15)).toEqual([97.5, 10, 0])
  // The engine's four properties, as function lists, are the same matrix.
  const engine = fromEngine({
    translate: { transform: [['translate', 97.5, 10, 0]] },
    rotate: { transform: [['rotate', 0, 0, 1, 45]] },
    scale: { transform: [['scale', 1.5, 1.5, 1]] },
    transform: { transform: [['skew', 10, 0]] },
  }, false)
  expect(differences(values, engine)).toEqual([])
  expect(fromBrowser(node({ translate: 'none', rotate: 'none', scale: 'none', transform: 'none' })).transform).toBeUndefined()
})

test('radii are the used ones: percentages of the box, scaled down together when they overlap', () => {
  const full = fromBrowser(node({ 'border-top-left-radius': '9999px', 'border-top-right-radius': '9999px', 'border-bottom-right-radius': '9999px', 'border-bottom-left-radius': '9999px' }))
  expect(full['border-top-left-radius']).toEqual({ kind: 'radius', h: 40, v: 40 })
  const percent = fromBrowser(node({ 'border-top-left-radius': '50%', 'border-top-right-radius': '0px', 'border-bottom-right-radius': '0px', 'border-bottom-left-radius': '0px' }))
  expect(percent['border-top-left-radius']).toEqual({ kind: 'radius', h: 60, v: 40 })
  expect(percent['border-top-right-radius']).toBeUndefined()
  expect(differences(full, fromEngine({ 'border-top-left-radius': 40, 'border-top-right-radius': 40, 'border-bottom-right-radius': 40, 'border-bottom-left-radius': 40 }, false))).toEqual([])
  expect(differences(percent, fromEngine({ 'border-top-left-radius': { pair: [60, 40] } }, false))).toEqual([])
})

test('a box shadow list, with the colour before or after the lengths', () => {
  const browser = fromBrowser(node({ 'box-shadow': 'rgba(0, 0, 0, 0.1) 0px 1px 3px 0px, oklch(0.5 0.1 200) 0px 0px 0px 1px inset' }))
  expect(browser['box-shadow']?.kind).toBe('shadows')
  const engine = fromEngine({ 'box-shadow': { shadows: [
    { x: 0, y: 1, blur: 3, spread: 0, inset: false, color: { srgb: [0, 0, 0, 26 / 255] } },
    { x: 0, y: 0, blur: 0, spread: 1, inset: true, color: { srgb: [0, 116 / 255, 122 / 255, 1] } },
  ] } }, false)
  expect(differences(browser, engine)).toEqual([])
  const moved = fromEngine({ 'box-shadow': { shadows: [{ x: 0, y: 2, blur: 3, spread: 0, inset: false, color: { srgb: [0, 0, 0, 26 / 255] } }] } }, false)
  expect(differences(browser, moved).map((d) => d.verdict)).toEqual(['differs'])
})

test('initial values are left out on both sides; a border without a style draws nothing', () => {
  const initial = { 'background-color': 'rgba(0, 0, 0, 0)', opacity: '1', 'border-top-width': '0px', 'border-top-style': 'none', 'border-top-color': 'rgb(0, 0, 0)', 'box-shadow': 'none', 'outline-style': 'none', 'outline-width': '3px', filter: 'none', visibility: 'visible', 'overflow-x': 'visible' }
  expect(fromBrowser(node(initial))).toEqual({})
  expect(fromEngine({ opacity: 1, 'border-top-width': 0, 'border-top-color': { srgb: [1, 0, 0, 1] } }, false)).toEqual({})
  // The engine sends no style for a solid side: `solid` is the painters' own.
  expect(fromEngine({ 'border-top-width': 2, 'border-top-color': { srgb: [1, 0, 0, 1] } }, false)['border-top-style']).toEqual({ kind: 'keyword', value: 'solid' })
  // `auto` and `scroll` are one thing to a native scroll view; a radius may be a sum of a percentage and a length.
  expect(differences(fromBrowser(node({ 'overflow-x': 'auto' })), fromEngine({ 'overflow-x': { keyword: 'scroll' } }, false))).toEqual([])
  expect(fromBrowser(node({ 'border-top-left-radius': 'calc(100% - 13px)' }))['border-top-left-radius']).toEqual({ kind: 'radius', h: 107, v: 67 })
  // What one side declares and the other does not is a difference.
  expect(differences(fromBrowser(node({ ...initial, opacity: '0.5' })), {})).toEqual([{ property: 'opacity', expected: { kind: 'number', value: 0.5 }, actual: undefined, verdict: 'differs' }])
})

test('a box takes no text styles; a text takes them, and a line height may be known only in em', () => {
  const style = { color: 'rgb(255, 0, 0)', 'font-size': '14px', 'font-weight': '600', 'line-height': '20px', 'letter-spacing': '0.35px', 'text-align': 'center', 'text-decoration-line': 'underline line-through', 'text-transform': 'uppercase' }
  expect(fromBrowser(node(style))).toEqual({})
  const text = fromBrowser(node(style, { text: true }))
  expect(Object.keys(text).sort()).toEqual(['color', 'font-size', 'font-weight', 'letter-spacing', 'line-height', 'text-align', 'text-decoration-line', 'text-transform'])
  const engine = fromEngine({ color: { srgb: [1, 0, 0, 1] }, 'font-size': 14, 'font-weight': 600, 'line-height': 20, 'letter-spacing': { em: 0.025 }, 'text-align': { keyword: 'center' }, 'text-decoration-line': { code: 3 }, 'text-transform': { keyword: 'uppercase' } }, true)
  expect(differences(text, engine)).toEqual([])
  // A text style the engine sends without a font size is compared as a multiple.
  const relative = fromEngine({ 'line-height': { em: 20 / 14 } }, true)
  expect(differences({ 'line-height': text['line-height'] }, relative)).toEqual([])
})

test('filters are compared function by function', () => {
  const browser = fromBrowser(node({ filter: 'blur(8px) brightness(0.5) drop-shadow(rgba(0, 0, 0, 0.15) 0px 4px 4px) hue-rotate(90deg)' }))
  const engine = (blur: number) => fromEngine({ filter: { filters: [['blur', blur], ['brightness', 0.5], ['drop-shadow', 0, 4, 4, { srgb: [0, 0, 0, 38 / 255] }], ['hue-rotate', 90]] } }, false)
  expect(differences(browser, engine(8))).toEqual([])
  expect(differences(browser, engine(6)).map((d) => d.verdict)).toEqual(['differs'])
})

test('a value in a form that is not compared is said to be so, not called equal', () => {
  const browser = fromBrowser(node({ 'mask-image': 'linear-gradient(rgb(255, 0, 0), rgb(0, 0, 255))', 'background-image': 'linear-gradient(rgb(255, 0, 0), rgb(0, 0, 255))' }))
  const engine = fromEngine({ 'mask-image': { opaque: 'Layers([..])' } }, false)
  expect(differences(browser, engine).map((d) => [d.property, d.verdict])).toEqual([['background-image', 'differs'], ['mask-image', 'uncompared']])
})

// ---- fromNative on Android (packages/bench/android: the view and nucss's box drawable) ----

const rgba = (r: number, g: number, b: number, a = 1) => ({ rgba: [r / 255, g / 255, b / 255, a], space: 'sRGB' })

/** A 100 x 50 dp view as the Android probe writes it, with a box drawable of `box`'s fields. */
function androidView(box: Partial<NonNullable<NonNullable<NativeView['android']>['box']>> | null, extra: Partial<NonNullable<NativeView['android']>> = {}): NativeView {
  return {
    class: 'NitroViewGroup',
    frame: [10, 20, 100, 50],
    bounds: [0, 0, 100, 50],
    center: [60, 45],
    alpha: 1,
    layer: undefined as never,
    android: {
      platform: { clipToOutline: false },
      box:
        box === null
          ? null
          : {
              background: null,
              widths: [0, 0, 0, 0],
              styles: ['none', 'none', 'none', 'none'],
              colors: [rgba(0, 0, 0), rgba(0, 0, 0), rgba(0, 0, 0), rgba(0, 0, 0)],
              radii: [[0, 0], [0, 0], [0, 0], [0, 0]],
              shadows: [],
              layers: 0,
              ...box,
            },
      ...extra,
    },
  }
}

const browserBox = (style: Record<string, string>): BrowserNode => ({ style, width: 100, height: 50, text: false })

test('Android: the box drawable’s background, borders, radii and shadows read as Chrome computes them', () => {
  const read = androidView({
    background: rgba(59, 130, 246),
    widths: [1, 1, 1, 1],
    styles: ['dashed', 'dashed', 'dashed', 'dashed'],
    colors: [rgba(161, 161, 170), rgba(161, 161, 170), rgba(161, 161, 170), rgba(161, 161, 170)],
    radii: [[8, 8], [8, 8], [8, 8], [8, 8]],
    shadows: [{ x: 0, y: 1, blur: 2, spread: 0, inset: false, color: rgba(0, 0, 0, 0.05) }],
  })
  const chrome = fromBrowser(
    browserBox({
      'background-color': 'rgb(59, 130, 246)',
      ...Object.fromEntries(['top', 'right', 'bottom', 'left'].flatMap((s) => [[`border-${s}-width`, '1px'], [`border-${s}-style`, 'dashed'], [`border-${s}-color`, 'rgb(161, 161, 170)']])),
      ...Object.fromEntries(['top-left', 'top-right', 'bottom-right', 'bottom-left'].map((c) => [`border-${c}-radius`, '8px'])),
      'box-shadow': 'rgba(0, 0, 0, 0.05) 0px 1px 2px 0px',
    }),
  )
  expect(differences(nativelyRead(chrome), fromNative(read, false))).toEqual([])
  // A wrong colour, width or missing shadow is a difference, not equal.
  const wrong = androidView({ background: rgba(59, 130, 247 - 10), widths: [2, 1, 1, 1], styles: ['dashed', 'dashed', 'dashed', 'dashed'] })
  const found = differences(nativelyRead(chrome), fromNative(wrong, false)).map((d) => d.property)
  expect(found).toContain('background-color')
  expect(found).toContain('border-top-width')
  expect(found).toContain('box-shadow')
})

test('Android: NitroUI’s own background and radius when no box drawable is there', () => {
  const read = androidView(null, { platform: { background: rgba(255, 0, 0), cornerRadius: 12, clipToOutline: false } })
  const chrome = fromBrowser(browserBox({ 'background-color': 'rgb(255, 0, 0)', ...Object.fromEntries(['top-left', 'top-right', 'bottom-right', 'bottom-left'].map((c) => [`border-${c}-radius`, '12px'])) }))
  expect(differences(nativelyRead(chrome), fromNative(read, false))).toEqual([])
})

test('Android: the animation matrix (from the top left) is the transform around its origin, its plane compared', () => {
  // rotate(90deg) around the centre (50, 25): from the top left, x' = -y + 75, y' = x - 25.
  const rotated = androidView(null, { matrix: [0, -1, 75, 1, 0, -25, 0, 0, 1] })
  const chrome = fromBrowser(browserBox({ transform: 'matrix(0, 1, -1, 0, 0, 0)' }))
  expect(differences(nativelyRead(chrome), fromNative(rotated, false))).toEqual([])
  // rotateX(60deg): Chrome's 4 x 4 has z entries the view doesn't hold; its plane (y scaled by cos 60°) is compared.
  const tilted = androidView(null, { matrix: [1, 0, 0, 0, 0.5, 12.5, 0, 0, 1] })
  const chrome3d = fromBrowser(browserBox({ transform: 'matrix3d(1, 0, 0, 0, 0, 0.5, 0.866025, 0, 0, -0.866025, 0.5, 0, 0, 0, 0, 1)' }))
  expect(differences(nativelyRead(chrome3d), fromNative(tilted, false))).toEqual([])
  // Turned the other way: a difference.
  const other = androidView(null, { matrix: [0, 1, 25, -1, 0, 75, 0, 0, 1] })
  expect(differences(nativelyRead(chrome), fromNative(other, false)).map((d) => d.property)).toEqual(['transform'])
})

test('Android: a text’s size, CSS weight, italics and colour', () => {
  const read: NativeView = { ...androidView(null), text: { pointSize: 18, weight: 0, cssWeight: 600, italic: true, color: rgba(24, 24, 27), alignment: 0 } }
  const chrome = fromBrowser({ style: { color: 'rgb(24, 24, 27)', 'font-size': '18px', 'font-weight': '600', 'font-style': 'italic' }, width: 0, height: 0, text: true })
  expect(differences(nativelyRead(chrome), fromNative(read, true))).toEqual([])
  const lighter: NativeView = { ...read, text: { ...read.text!, cssWeight: 400 } }
  expect(differences(nativelyRead(chrome), fromNative(lighter, true)).map((d) => d.property)).toEqual(['font-weight'])
})

test('a frame snapped to the device pixel grid, as the engine snaps it', () => {
  // Whole points on a whole grid stay as they are.
  expect(snappedFrame([10, 10, 104, 64], 3)).toEqual([10, 10, 104, 64])
  // 2.8125 px per dp (a 450 dpi Android phone): 10 dp is 28.125 px, so the view sits at 28 px.
  expect(snappedFrame([10, 10, 104, 64], 2.8125)).toEqual([28 / 2.8125, 28 / 2.8125, 293 / 2.8125, 180 / 2.8125])
  // 2.625 px per dp (420 dpi): 26.25 → 26; the right edge 114 dp = 299.25 → 299.
  expect(snappedFrame([10, 10, 104, 64], 2.625)).toEqual([26 / 2.625, 26 / 2.625, 273 / 2.625, 168 / 2.625])
  // The size is the difference of the rounded edges, so it depends on where the box is: 10 dp at 0 and at 10.
  expect(snappedFrame([0, 0, 10, 10], 2.8125)[2]).toBe(28 / 2.8125)
  expect(snappedFrame([0, 10, 10, 10], 2.8125)[3]).toBe(28 / 2.8125)
  expect(snappedFrame([0, 0, 10, 10], 2.8125, { parentAbs: [0.15, 0] })[2]).toBe(29 / 2.8125)
  // A half pixel rounds up, as Yoga's rule (and within 1e-4 of one half).
  expect(snappedFrame([0.2, 0, 1, 1], 2.5)).toEqual([1 / 2.5, 0, 2 / 2.5, 3 / 2.5])
  // A text styled by CSS: its position floored, its size its own rounded up, wherever it is.
  expect(snappedFrame([10, 30, 60, 10], 2.8125, { text: true })).toEqual([28 / 2.8125, 84 / 2.8125, 169 / 2.8125, 29 / 2.8125])
  expect(snappedFrame([10, 30, 60, 10], 3, { text: true })).toEqual([10, 30, 60, 10])
})

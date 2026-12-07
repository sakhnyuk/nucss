// Paint values in one form, whoever computed them, and their comparison.
//
// A browser says what an element looks like through `getComputedStyle` (strings); nucss's engine says it
// through the records it sends a native painter (crates/css-paint's wire, read by crates/nuc-paint-dump). This
// module turns both into the same values (colours as numbers in a colour space, lengths in px, radii as they are
// used, shadows as lists, the transform properties as one matrix) and compares them with tolerances. Nothing here
// knows about Chrome's process or the engine's library: a later check that reads the values from native views
// (a `UIView`'s layer, an Android `View`) needs only a third `from…` function beside `fromBrowser` and
// `fromEngine`.
//
// A value that is the property's initial value is left out on both sides: the engine sends nothing for what the
// CSS does not declare (the platform's default stays), and a browser reports the initial value.

/** Linear-light sRGB, not clamped, with straight alpha; `space` when the value was delivered clipped to one. */
export interface Color {
  kind: 'color'
  linear: [number, number, number]
  alpha: number
  /** The colour space the value was sent in (the engine sends 8-bit sRGB or Display P3 floats). */
  space?: 'srgb' | 'p3'
}
export interface Shadow {
  x: number
  y: number
  blur: number
  spread: number
  inset: boolean
  color: Color | undefined
}
export interface FilterFunction {
  name: string
  /** `blur`: px; `hue-rotate`: degrees; `drop-shadow`: x, y, blur in px; the others: a number, 1 for 100%. */
  amounts: number[]
  color?: Color
}
export type Value =
  | { kind: 'number'; value: number }
  | { kind: 'keyword'; value: string }
  | Color
  | { kind: 'radius'; h: number; v: number }
  | { kind: 'shadows'; list: Shadow[] }
  /** `filter`, `backdrop-filter`: the functions in order, each with its amount (px, a number or degrees). */
  | { kind: 'filters'; list: FilterFunction[] }
  /**
   * Column-major 4 x 4, as CSS writes `matrix3d()`. `flat`: only the plane z = 0 is known (its x, y and w rows and
   * columns: an Android view's animation matrix), so only those entries are compared.
   */
  | { kind: 'matrix'; m: number[]; flat?: boolean }
  /** Lengths in px: `transform-origin` (x, y, z). */
  | { kind: 'numbers'; list: number[] }
  /** A length that one side may only know as a multiple of the font size (`line-height: 1.5`). */
  | { kind: 'length'; px?: number; em?: number }
  /** Declared, but in a form this module does not compare yet. */
  | { kind: 'opaque'; text: string }

/** The compared values of one node: CSS property (or `transform`, the composed one) to value. */
export type Values = Record<string, Value>

// ---- Colours ----

const toLinear = (c: number): number => {
  const a = Math.abs(c)
  return a <= 0.04045 ? c / 12.92 : Math.sign(c) * ((a + 0.055) / 1.055) ** 2.4
}
const toGamma = (c: number): number => {
  const a = Math.abs(c)
  return a <= 0.0031308 ? c * 12.92 : Math.sign(c) * (1.055 * a ** (1 / 2.4) - 0.055)
}
type Triple = [number, number, number]
const mul = (m: number[], [x, y, z]: Triple): Triple => [
  m[0] * x + m[1] * y + m[2] * z,
  m[3] * x + m[4] * y + m[5] * z,
  m[6] * x + m[7] * y + m[8] * z,
]
// CSS Color 4's matrices, linear-light, D65.
const SRGB_TO_P3 = [0.8224619687, 0.1775380313, 0, 0.0331941989, 0.9668058011, 0, 0.0170826307, 0.0723974407, 0.9105199286]
const P3_TO_SRGB = [1.2249401763, -0.2249401763, 0, -0.0420569547, 1.0420569547, 0, -0.0196375546, -0.0786360456, 1.0982736002]
const SRGB_TO_XYZ = [0.4123907993, 0.3575843394, 0.1804807884, 0.2126390059, 0.7151686788, 0.0721923154, 0.0193308187, 0.1191947798, 0.9505321522]
const XYZ_TO_SRGB = [3.2409699419, -1.5373831776, -0.4986107603, -0.9692436363, 1.8759675015, 0.0415550574, 0.0556300797, -0.2039769589, 1.0569715142]
// Bradford, D50 to D65.
const D50_TO_D65 = [0.9554734528, -0.0230985368, 0.0632593086, -0.0283697069, 1.0099954580, 0.0210413990, 0.0123140016, -0.0205076964, 1.3303659366]

function oklabToLinear([L, a, b]: Triple): Triple {
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3
  return [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ]
}

function labToLinear([L, a, b]: Triple): Triple {
  const fy = (L + 16) / 116
  const fx = fy + a / 500
  const fz = fy - b / 200
  const e = 216 / 24389
  const k = 24389 / 27
  const x = fx ** 3 > e ? fx ** 3 : (116 * fx - 16) / k
  const y = L > k * e ? fy ** 3 : L / k
  const z = fz ** 3 > e ? fz ** 3 : (116 * fz - 16) / k
  // The D50 white of CSS Color 4.
  return mul(XYZ_TO_SRGB, mul(D50_TO_D65, [x * 0.96422, y, z * 0.82521]))
}

const polar = (c: number, hDegrees: number): [number, number] => [c * Math.cos((hDegrees * Math.PI) / 180), c * Math.sin((hDegrees * Math.PI) / 180)]

/** A number of a colour function: `none` is 0, a percentage is a share of `whole`. */
function component(text: string, whole: number): number {
  if (text === 'none') return 0
  return text.endsWith('%') ? (Number.parseFloat(text) / 100) * whole : Number.parseFloat(text)
}

/** A colour as a browser serializes a computed one; `undefined` for a form this does not read. */
export function parseColor(text: string): Color | undefined {
  const value = text.trim()
  if (value === 'transparent') return { kind: 'color', linear: [0, 0, 0], alpha: 0 }
  const call = /^([a-z-]+)\((.*)\)$/i.exec(value)
  if (call === null) return undefined
  const name = call[1].toLowerCase()
  const [main, alphaText] = call[2].split('/').map((part) => part.trim())
  const parts = main.split(/[\s,]+/).filter((part) => part !== '')
  const color = (linear: Triple, alpha: number | undefined): Color => ({ kind: 'color', linear, alpha: Math.min(1, Math.max(0, alpha ?? 1)) })
  const slashAlpha = alphaText === undefined ? undefined : component(alphaText, 1)
  switch (name) {
    case 'rgb':
    case 'rgba': {
      if (parts.length < 3) return undefined
      const [r, g, b] = parts.slice(0, 3).map((part) => component(part, 255) / 255)
      const alpha = slashAlpha ?? (parts[3] === undefined ? undefined : component(parts[3], 1))
      return color([toLinear(r), toLinear(g), toLinear(b)], alpha)
    }
    case 'oklab':
      return color(oklabToLinear([component(parts[0], 1), component(parts[1], 0.4), component(parts[2], 0.4)]), slashAlpha)
    case 'oklch': {
      const [a, b] = polar(component(parts[1], 0.4), component(parts[2], 1))
      return color(oklabToLinear([component(parts[0], 1), a, b]), slashAlpha)
    }
    case 'lab':
      return color(labToLinear([component(parts[0], 100), component(parts[1], 125), component(parts[2], 125)]), slashAlpha)
    case 'lch': {
      const [a, b] = polar(component(parts[1], 150), component(parts[2], 1))
      return color(labToLinear([component(parts[0], 100), a, b]), slashAlpha)
    }
    case 'color': {
      const [r, g, b] = parts.slice(1, 4).map((part) => component(part, 1))
      switch (parts[0]) {
        case 'srgb':
          return color([toLinear(r), toLinear(g), toLinear(b)], slashAlpha)
        case 'srgb-linear':
          return color([r, g, b], slashAlpha)
        case 'display-p3':
          return color(mul(P3_TO_SRGB, [toLinear(r), toLinear(g), toLinear(b)]), slashAlpha)
        case 'xyz':
        case 'xyz-d65':
          return color(mul(XYZ_TO_SRGB, [r, g, b]), slashAlpha)
        default:
          return undefined
      }
    }
    default:
      return undefined
  }
}

/** The colour as it is drawn in `space`: gamma-encoded and clipped to the space, as browsers clip. */
export function encoded(color: Color, space: 'srgb' | 'p3'): Triple {
  const linear = space === 'p3' ? mul(SRGB_TO_P3, color.linear) : color.linear
  return linear.map((c) => Math.min(1, Math.max(0, toGamma(c)))) as Triple
}

export function fromSrgb([r, g, b, a]: number[]): Color {
  return { kind: 'color', linear: [toLinear(r), toLinear(g), toLinear(b)], alpha: a, space: 'srgb' }
}

export function fromP3([r, g, b, a]: number[]): Color {
  return { kind: 'color', linear: mul(P3_TO_SRGB, [toLinear(r), toLinear(g), toLinear(b)]), alpha: a, space: 'p3' }
}

// ---- Transforms: column-major 4 x 4 ----

export type Matrix = number[]
export const IDENTITY: Matrix = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]

/** `a · b`: `b` is applied to a point first. */
export function multiply(a: Matrix, b: Matrix): Matrix {
  const out = new Array<number>(16).fill(0)
  for (let column = 0; column < 4; column++) {
    for (let row = 0; row < 4; row++) {
      let sum = 0
      for (let k = 0; k < 4; k++) sum += a[k * 4 + row] * b[column * 4 + k]
      out[column * 4 + row] = sum
    }
  }
  return out
}

const radians = (degrees: number): number => (degrees * Math.PI) / 180

/** One transform function: its name and numbers (lengths in px, angles in degrees). */
export type TransformFunction = [name: string, ...numbers: number[]]

export function matrixOf([name, ...n]: TransformFunction): Matrix {
  switch (name) {
    case 'translate':
      return [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, n[0] ?? 0, n[1] ?? 0, n[2] ?? 0, 1]
    case 'scale':
      return [n[0] ?? 1, 0, 0, 0, 0, n[1] ?? n[0] ?? 1, 0, 0, 0, 0, n[2] ?? 1, 0, 0, 0, 0, 1]
    case 'rotate': {
      // CSS Transforms 2 §13.1: the axis (x, y, z) and the angle.
      let [x, y, z] = [n[0], n[1], n[2]]
      const length = Math.hypot(x, y, z)
      if (length === 0) return IDENTITY
      x /= length
      y /= length
      z /= length
      const half = radians(n[3]) / 2
      const sc = Math.sin(half) * Math.cos(half)
      const sq = Math.sin(half) ** 2
      return [
        1 - 2 * (y * y + z * z) * sq, 2 * (x * y * sq + z * sc), 2 * (x * z * sq - y * sc), 0,
        2 * (x * y * sq - z * sc), 1 - 2 * (x * x + z * z) * sq, 2 * (y * z * sq + x * sc), 0,
        2 * (x * z * sq + y * sc), 2 * (y * z * sq - x * sc), 1 - 2 * (x * x + y * y) * sq, 0,
        0, 0, 0, 1,
      ]
    }
    case 'skew':
      return [1, Math.tan(radians(n[1] ?? 0)), 0, 0, Math.tan(radians(n[0] ?? 0)), 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]
    case 'perspective': {
      const m = [...IDENTITY]
      if (n[0] !== 0) m[11] = -1 / n[0]
      return m
    }
    case 'matrix':
      return [n[0], n[1], 0, 0, n[2], n[3], 0, 0, 0, 0, 1, 0, n[4], n[5], 0, 1]
    case 'matrix3d':
      return n.slice(0, 16)
    default:
      throw new Error(`unknown transform function ${name}`)
  }
}

export const compose = (functions: TransformFunction[]): Matrix => functions.reduce((m, f) => multiply(m, matrixOf(f)), IDENTITY)

const isIdentity = (m: Matrix): boolean => m.every((x, i) => Math.abs(x - IDENTITY[i]) < 1e-9)

// ---- A browser's computed style ----

/** What a check reads of an element in a browser: computed style strings and the border box (untransformed). */
export interface BrowserNode {
  style: Record<string, string>
  width: number
  height: number
  /** A text: it takes `color` and the text styles. A box takes neither, as in the engine. */
  text: boolean
}

/** The engine's `transform-origin` for a box, left out when it is the centre, as a browser's is. */
function engineOrigin(json: unknown, width: number, height: number): Value | undefined {
  if (typeof json !== 'object' || json === null || !Array.isArray((json as { numbers?: unknown }).numbers)) return undefined
  const [x, y, z] = (json as { numbers: number[] }).numbers
  if (Math.abs(x - width / 2) <= 0.01 && Math.abs(y - height / 2) <= 0.01 && (z ?? 0) === 0) return undefined
  return { kind: 'numbers', list: [x, y, z ?? 0] }
}

/** The properties a check asks a browser for (`getComputedStyle(element).getPropertyValue`). */
export const BROWSER_PROPERTIES = [
  'background-color', 'background-image', 'color', 'opacity',
  'border-top-width', 'border-right-width', 'border-bottom-width', 'border-left-width',
  'border-top-style', 'border-right-style', 'border-bottom-style', 'border-left-style',
  'border-top-color', 'border-right-color', 'border-bottom-color', 'border-left-color',
  'border-top-left-radius', 'border-top-right-radius', 'border-bottom-right-radius', 'border-bottom-left-radius',
  'outline-style', 'outline-width', 'outline-color', 'outline-offset',
  'box-shadow', 'translate', 'rotate', 'scale', 'transform', 'transform-origin',
  'filter', 'backdrop-filter', 'mix-blend-mode', 'clip-path', 'mask-image', 'visibility', 'overflow-x', 'overflow-y', 'z-index',
  'font-size', 'font-weight', 'font-style', 'line-height', 'letter-spacing', 'text-align', 'text-transform',
  'text-decoration-line', 'text-decoration-style', 'text-decoration-color', 'text-shadow', 'text-indent',
  // Read for the frame check only: a `display: contents` element has no box to compare.
  'display',
] as const

const px = (text: string | undefined): number => (text === undefined ? 0 : Number.parseFloat(text) || 0)
const SIDES = ['top', 'right', 'bottom', 'left'] as const
const CORNERS = ['top-left', 'top-right', 'bottom-right', 'bottom-left'] as const
const number = (value: number): Value => ({ kind: 'number', value })
const keyword = (value: string): Value => ({ kind: 'keyword', value })

/** Splits at commas and spaces that are outside parentheses. */
function split(text: string, separator: ',' | ' '): string[] {
  const parts: string[] = []
  let depth = 0
  let current = ''
  for (const char of text) {
    if (char === '(') depth += 1
    if (char === ')') depth -= 1
    if (depth === 0 && char === separator) {
      if (current.trim() !== '') parts.push(current.trim())
      current = ''
    } else current += char
  }
  if (current.trim() !== '') parts.push(current.trim())
  return parts
}

function parseShadows(text: string): Shadow[] {
  if (text === 'none' || text === '') return []
  return split(text, ',').map((layer) => {
    const tokens = split(layer, ' ')
    const inset = tokens.includes('inset')
    const colorText = tokens.find((token) => token !== 'inset' && Number.isNaN(Number.parseFloat(token)))
    const lengths = tokens.filter((token) => token !== 'inset' && token !== colorText).map(px)
    return { x: lengths[0] ?? 0, y: lengths[1] ?? 0, blur: lengths[2] ?? 0, spread: lengths[3] ?? 0, inset, color: colorText === undefined ? undefined : parseColor(colorText) }
  })
}

function parseFilters(text: string | undefined): Value | undefined {
  if (text === undefined || text === 'none' || text === '') return undefined
  const list: FilterFunction[] = []
  for (const part of split(text, ' ')) {
    const call = /^([a-z-]+)\((.*)\)$/.exec(part)
    if (call === null) return { kind: 'opaque', text }
    if (call[1] === 'drop-shadow') {
      const [shadow] = parseShadows(call[2])
      if (shadow.color === undefined) return { kind: 'opaque', text }
      list.push({ name: 'drop-shadow', amounts: [shadow.x, shadow.y, shadow.blur], color: shadow.color })
    } else if (call[1] === 'url') return { kind: 'opaque', text }
    else list.push({ name: call[1], amounts: [call[2].endsWith('%') ? Number.parseFloat(call[2]) / 100 : Number.parseFloat(call[2])] })
  }
  return { kind: 'filters', list }
}

function engineFilters(json: Json | undefined): Value | undefined {
  if (json === undefined) return undefined
  if (typeof json !== 'object' || !Array.isArray(json.filters)) return { kind: 'opaque', text: JSON.stringify(json) }
  const list: FilterFunction[] = []
  for (const [name, ...rest] of json.filters as [string, ...unknown[]][]) {
    if (name === 'opaque') return { kind: 'opaque', text: JSON.stringify(json) }
    if (name === 'drop-shadow') {
      const color = engineColor(rest[3] as Json)
      if (color?.kind !== 'color') return { kind: 'opaque', text: JSON.stringify(json) }
      list.push({ name, amounts: rest.slice(0, 3) as number[], color })
    } else list.push({ name, amounts: [rest[0] as number] })
  }
  return list.length === 0 ? undefined : { kind: 'filters', list }
}

/** The functions of a computed `translate`, `rotate`, `scale` or `transform`, percentages resolved on the box. */
function browserTransform(node: BrowserNode): Matrix {
  const { style, width, height } = node
  const functions: TransformFunction[] = []
  const length = resolved
  if (style.translate !== undefined && style.translate !== 'none') {
    const [x, y, z] = split(style.translate, ' ')
    functions.push(['translate', length(x, width), length(y, height), px(z)])
  }
  if (style.rotate !== undefined && style.rotate !== 'none') {
    const parts = split(style.rotate, ' ')
    const angle = Number.parseFloat(parts.at(-1)!)
    const axis = parts.length === 1 ? [0, 0, 1] : parts.length === 2 ? { x: [1, 0, 0], y: [0, 1, 0], z: [0, 0, 1] }[parts[0]] ?? [0, 0, 1] : parts.slice(0, 3).map(Number)
    functions.push(['rotate', axis[0], axis[1], axis[2], angle])
  }
  if (style.scale !== undefined && style.scale !== 'none') {
    const [x, y, z] = split(style.scale, ' ').map(Number)
    functions.push(['scale', x, y ?? x, z ?? 1])
  }
  const transform = /^(matrix|matrix3d)\((.*)\)$/.exec(style.transform ?? 'none')
  if (transform !== null) functions.push([transform[1], ...transform[2].split(',').map(Number)])
  return compose(functions)
}

/** The corner radii as they are used: percentages of the box, scaled down together when two overlap (CSS Backgrounds 3 §5.5). */
function browserRadii(node: BrowserNode): { h: number; v: number }[] {
  const radii = CORNERS.map((corner) => {
    const [h, v] = split(node.style[`border-${corner}-radius`] ?? '0px', ' ')
    return { h: Math.max(0, resolved(h, node.width)), v: Math.max(0, resolved(v ?? h, node.height)) }
  })
  const [tl, tr, br, bl] = radii
  const ratios = [
    [node.width, tl.h + tr.h],
    [node.width, bl.h + br.h],
    [node.height, tl.v + bl.v],
    [node.height, tr.v + br.v],
  ]
  let factor = 1
  for (const [side, sum] of ratios) if (sum > side && sum > 0) factor = Math.min(factor, side / sum)
  return radii.map(({ h, v }) => ({ h: h * factor, v: v * factor }))
}

/**
 * `overflow: auto` and `scroll` differ in a browser by when scrollbars show. A native scroll view shows its
 * indicators only while it scrolls, whichever was written: the engine tells a painter `scroll` for both.
 */
const scrolls = (overflow: string): string => (overflow === 'auto' ? 'scroll' : overflow)

/** A computed length that may be a percentage of `whole` or a sum of one and a length (`calc(100% - 13px)`). */
function resolved(text: string | undefined, whole: number): number {
  if (text === undefined) return 0
  const sum = /^calc\((.*)\)$/.exec(text.trim())
  if (sum === null) return text.trim().endsWith('%') ? (Number.parseFloat(text) / 100) * whole : px(text)
  let total = 0
  let sign = 1
  for (const token of sum[1].split(/\s+/)) {
    if (token === '+') sign = 1
    else if (token === '-') sign = -1
    else total += sign * resolved(token, whole)
  }
  return total
}

const opaqueUnlessInitial = (text: string | undefined, initial: string): Value | undefined => (text === undefined || text === initial || text === '' ? undefined : { kind: 'opaque', text })

export function fromBrowser(node: BrowserNode): Values {
  const { style } = node
  const out: Values = {}
  const set = (name: string, value: Value | undefined): void => {
    if (value !== undefined) out[name] = value
  }
  const color = (text: string | undefined): Value | undefined => {
    if (text === undefined) return undefined
    const parsed = parseColor(text)
    return parsed ?? { kind: 'opaque', text }
  }
  const visible = (parsed: Value | undefined): Value | undefined => (parsed?.kind === 'color' && parsed.alpha === 0 ? undefined : parsed)

  set('background-color', visible(color(style['background-color'])))
  set('background-image', opaqueUnlessInitial(style['background-image'], 'none'))
  if (style.opacity !== undefined && Number(style.opacity) !== 1) set('opacity', number(Number(style.opacity)))
  for (const side of SIDES) {
    // A border with no style has no width, and its colour draws nothing.
    const lineStyle = style[`border-${side}-style`] ?? 'none'
    const width = px(style[`border-${side}-width`])
    if (lineStyle === 'none' || lineStyle === 'hidden' || width === 0) continue
    set(`border-${side}-width`, number(width))
    set(`border-${side}-style`, keyword(lineStyle))
    set(`border-${side}-color`, color(style[`border-${side}-color`]))
  }
  browserRadii(node).forEach((radius, i) => {
    if (radius.h > 0 && radius.v > 0) set(`border-${CORNERS[i]}-radius`, { kind: 'radius', ...radius })
  })
  const outline = style['outline-style'] ?? 'none'
  if (outline !== 'none' && px(style['outline-width']) > 0) {
    set('outline-style', keyword(outline))
    set('outline-width', number(px(style['outline-width'])))
    set('outline-color', color(style['outline-color']))
    if (px(style['outline-offset']) !== 0) set('outline-offset', number(px(style['outline-offset'])))
  }
  const shadows = parseShadows(style['box-shadow'] ?? 'none')
  if (shadows.length > 0) set('box-shadow', { kind: 'shadows', list: shadows })
  const matrix = browserTransform(node)
  if (!isIdentity(matrix)) {
    set('transform', { kind: 'matrix', m: matrix })
    // The point the matrix turns around: the box's centre unless declared.
    const [x, y, z] = split(style['transform-origin'] ?? '', ' ').map(px)
    if (x !== undefined && (Math.abs(x - node.width / 2) > 0.01 || Math.abs((y ?? 0) - node.height / 2) > 0.01 || (z ?? 0) !== 0)) set('transform-origin', { kind: 'numbers', list: [x, y ?? 0, z ?? 0] })
  }
  if (style['z-index'] !== undefined && style['z-index'] !== 'auto' && style['z-index'] !== '') set('z-index', number(Number(style['z-index'])))
  set('filter', parseFilters(style.filter))
  set('backdrop-filter', parseFilters(style['backdrop-filter']))
  set('clip-path', opaqueUnlessInitial(style['clip-path'], 'none'))
  set('mask-image', opaqueUnlessInitial(style['mask-image'], 'none'))
  if (style['mix-blend-mode'] !== undefined && style['mix-blend-mode'] !== 'normal') set('mix-blend-mode', keyword(style['mix-blend-mode']))
  if (style.visibility !== undefined && style.visibility !== 'visible') set('visibility', keyword(style.visibility))
  for (const axis of ['x', 'y'] as const) {
    const overflow = style[`overflow-${axis}`]
    if (overflow !== undefined && overflow !== 'visible') set(`overflow-${axis}`, keyword(scrolls(overflow)))
  }
  if (node.text) {
    const size = px(style['font-size'])
    set('color', color(style.color))
    set('font-size', number(size))
    set('font-weight', number(Number(style['font-weight'])))
    if (style['font-style'] !== undefined && style['font-style'] !== 'normal') set('font-style', keyword(style['font-style']))
    if (style['line-height'] !== undefined && style['line-height'] !== 'normal') set('line-height', { kind: 'length', px: px(style['line-height']), em: size === 0 ? undefined : px(style['line-height']) / size })
    if (style['letter-spacing'] !== undefined && style['letter-spacing'] !== 'normal' && px(style['letter-spacing']) !== 0) {
      set('letter-spacing', { kind: 'length', px: px(style['letter-spacing']), em: size === 0 ? undefined : px(style['letter-spacing']) / size })
    }
    if (style['text-align'] !== undefined && style['text-align'] !== 'start') set('text-align', keyword(style['text-align']))
    if (style['text-transform'] !== undefined && style['text-transform'] !== 'none') set('text-transform', keyword(style['text-transform']))
    const line = style['text-decoration-line']
    if (line !== undefined && line !== 'none') {
      set('text-decoration-line', keyword(line.split(' ').sort().join(' ')))
      if (style['text-decoration-style'] !== undefined && style['text-decoration-style'] !== 'solid') set('text-decoration-style', keyword(style['text-decoration-style']))
    }
    const textShadows = parseShadows(style['text-shadow'] ?? 'none')
    if (textShadows.length > 0) set('text-shadow', { kind: 'shadows', list: textShadows })
    // A percentage is of the containing block, which a node's own styles do not say.
    const indent = style['text-indent'] ?? '0px'
    if (indent.includes('%')) set('text-indent', { kind: 'opaque', text: indent })
    else if (px(indent) !== 0) set('text-indent', number(px(indent)))
  }
  return out
}

// ---- The engine's paint records, as crates/nuc-paint-dump writes them ----

type Json = number | { [key: string]: unknown }

function engineColor(json: Json | undefined): Value | undefined {
  if (json === undefined || typeof json === 'number') return undefined
  if (Array.isArray(json.srgb)) return fromSrgb(json.srgb as number[])
  if (Array.isArray(json.p3)) return fromP3(json.p3 as number[])
  return { kind: 'opaque', text: JSON.stringify(json) }
}

const opaqueJson = (json: Json | undefined): Value | undefined => (json === undefined ? undefined : { kind: 'opaque', text: JSON.stringify(json) })
const named = (json: Json | undefined): string | undefined => (typeof json === 'object' && typeof json.keyword === 'string' ? json.keyword : undefined)

/** `text-decoration-line`'s bits (css_schema::TextDecorationLine). */
const DECORATION_LINES: [number, string][] = [[1, 'underline'], [2, 'line-through'], [4, 'overline']]

/** `size`: the node's border box, for the values that are told apart from a default by it (`transform-origin`). */
export function fromEngine(styles: Record<string, Json>, text: boolean, size: { width: number; height: number } = { width: 0, height: 0 }): Values {
  const out: Values = {}
  const set = (name: string, value: Value | undefined): void => {
    if (value !== undefined) out[name] = value
  }
  const num = (name: string): number | undefined => (typeof styles[name] === 'number' ? (styles[name] as number) : undefined)
  const visible = (parsed: Value | undefined): Value | undefined => (parsed?.kind === 'color' && parsed.alpha === 0 ? undefined : parsed)
  const handled = new Set<string>()
  const take = (name: string): Json | undefined => {
    handled.add(name)
    return styles[name]
  }

  set('background-color', visible(engineColor(take('background-color'))))
  set('background-image', opaqueJson(take('background-image')))
  const opacity = take('opacity')
  if (typeof opacity === 'number' && opacity !== 1) set('opacity', number(opacity))
  for (const side of SIDES) {
    // `solid` is the painters' own style: the engine sends a side's width and no style for it (css-paint).
    const lineStyle = named(take(`border-${side}-style`)) ?? 'solid'
    const width = take(`border-${side}-width`)
    const sideColor = take(`border-${side}-color`)
    if (lineStyle === 'none' || lineStyle === 'hidden' || typeof width !== 'number' || width === 0) continue
    set(`border-${side}-width`, number(width))
    set(`border-${side}-style`, keyword(lineStyle))
    set(`border-${side}-color`, engineColor(sideColor))
  }
  for (const corner of CORNERS) {
    const radius = take(`border-${corner}-radius`)
    if (typeof radius === 'number' && radius > 0) set(`border-${corner}-radius`, { kind: 'radius', h: radius, v: radius })
    else if (typeof radius === 'object' && Array.isArray(radius.pair) && radius.pair[0] > 0 && radius.pair[1] > 0) set(`border-${corner}-radius`, { kind: 'radius', h: radius.pair[0], v: radius.pair[1] })
    else if (radius !== undefined && typeof radius !== 'number') set(`border-${corner}-radius`, opaqueJson(radius))
  }
  const outline = named(take('outline-style'))
  const outlineWidth = take('outline-width')
  const outlineColor = take('outline-color')
  const outlineOffset = take('outline-offset')
  if (outline !== undefined && outline !== 'none' && typeof outlineWidth === 'number' && outlineWidth > 0) {
    set('outline-style', keyword(outline))
    set('outline-width', number(outlineWidth))
    set('outline-color', engineColor(outlineColor))
    if (typeof outlineOffset === 'number' && outlineOffset !== 0) set('outline-offset', number(outlineOffset))
  }
  const shadows = (name: string): void => {
    const shadow = take(name)
    if (typeof shadow === 'object' && Array.isArray(shadow.shadows)) {
      const list = (shadow.shadows as { x: number; y: number; blur: number; spread: number; inset: boolean; color: Json }[]).map((s) => {
        const parsed = engineColor(s.color)
        return { x: s.x, y: s.y, blur: s.blur, spread: s.spread, inset: s.inset, color: parsed?.kind === 'color' ? parsed : undefined }
      })
      if (list.length > 0) set(name, { kind: 'shadows', list })
    } else set(name, opaqueJson(shadow))
  }
  shadows('box-shadow')
  // The four transform properties, in the order CSS applies them.
  const functions: TransformFunction[] = []
  let transformOpaque: Json | undefined
  for (const name of ['translate', 'rotate', 'scale', 'transform']) {
    const value = take(name)
    if (value === undefined) continue
    if (typeof value === 'object' && Array.isArray(value.transform)) functions.push(...(value.transform as TransformFunction[]))
    else transformOpaque = value
  }
  const origin = take('transform-origin')
  if (transformOpaque !== undefined) set('transform', opaqueJson(transformOpaque))
  else if (functions.length > 0 && !isIdentity(compose(functions))) {
    set('transform', { kind: 'matrix', m: compose(functions) })
    set('transform-origin', engineOrigin(origin, size.width, size.height))
  }
  const z = take('z-index')
  if (typeof z === 'number') set('z-index', number(z))
  else if (typeof z === 'object' && typeof z.int === 'number') set('z-index', number(z.int))
  for (const name of ['filter', 'backdrop-filter']) set(name, engineFilters(take(name)))
  for (const name of ['clip-path', 'mask-image']) set(name, opaqueJson(take(name)))
  for (const name of ['mix-blend-mode', 'visibility', 'overflow-x', 'overflow-y']) {
    const value = take(name)
    const word = named(value)
    if (word !== undefined && word !== 'normal' && word !== 'visible') set(name, keyword(name.startsWith('overflow') ? scrolls(word) : word))
    else if (value !== undefined && word === undefined) set(name, opaqueJson(value))
  }
  if (text) {
    set('color', engineColor(take('color')))
    const size = num('font-size')
    for (const name of ['font-size', 'font-weight']) {
      const value = take(name)
      if (typeof value === 'number') set(name, number(value))
      else if (value !== undefined) set(name, opaqueJson(value))
    }
    // `text-indent`: the length in pt, then `hanging` and `each-line` as 0 or 1; a fourth number is a percentage.
    const indent = take('text-indent')
    if (typeof indent === 'object' && Array.isArray(indent.numbers) && indent.numbers.length === 3) {
      if (indent.numbers[0] !== 0) set('text-indent', number(indent.numbers[0] as number))
    } else if (indent !== undefined) set('text-indent', opaqueJson(indent))
    const style = named(take('font-style'))
    if (style !== undefined && style !== 'normal') set('font-style', keyword(style))
    for (const name of ['line-height', 'letter-spacing']) {
      const value = take(name)
      if (typeof value === 'number') {
        if (!(name === 'letter-spacing' && value === 0)) set(name, { kind: 'length', px: value, em: size === undefined || size === 0 ? undefined : value / size })
      } else if (typeof value === 'object' && typeof value.em === 'number') {
        if (!(name === 'letter-spacing' && value.em === 0)) set(name, { kind: 'length', em: value.em, px: size === undefined ? undefined : value.em * size })
      } else if (value !== undefined) set(name, opaqueJson(value))
    }
    const align = named(take('text-align'))
    if (align !== undefined && align !== 'start') set('text-align', keyword(align))
    const transform = named(take('text-transform'))
    if (transform !== undefined && transform !== 'none') set('text-transform', keyword(transform))
    const line = take('text-decoration-line')
    if (typeof line === 'object' && typeof line.code === 'number' && line.code !== 0) {
      const bits = line.code
      set('text-decoration-line', keyword(DECORATION_LINES.filter(([bit]) => (bits & bit) !== 0).map(([, name]) => name).sort().join(' ')))
      const decoration = named(take('text-decoration-style'))
      if (decoration !== undefined && decoration !== 'solid') set('text-decoration-style', keyword(decoration))
    }
    shadows('text-shadow')
  }
  return out
}

// ---- What a platform's views hold (nuc-bench in the app) ----

/** A colour as the probe writes it (packages/bench): extended sRGB components and alpha, 0…1. */
type NativeColor = { rgba: number[]; space: string } | null | undefined
/** One layer as the probe writes it. */
interface NativeLayer {
  class: string
  name?: string
  frame: number[]
  opacity: number
  hidden: boolean
  background: NativeColor
  cornerRadius: number
  maskedCorners: number
  borderWidth: number
  borderColor: NativeColor
  shadow: { color: NativeColor; opacity: number; radius: number; offset: number[] }
  shadowPathBounds?: number[]
  transform: number[]
  anchor: number[]
  fill?: NativeColor
  stroke?: NativeColor
  lineWidth?: number
  pathBounds?: number[]
  /** Whether the path fills each corner of its bounds (top-left, top-right, bottom-right, bottom-left). */
  pathCorners?: boolean[]
  layers?: NativeLayer[]
  /** iOS: the keys of the animations Core Animation plays on the layer now (absent: none). */
  animations?: string[]
  /** iOS: the values on screen at this moment, when the layer has animations (the presentation layer's). */
  shown?: { opacity: number; transform: number[] }
  /** iOS: the layer object's address (the same after a change: the layer was kept). */
  address?: string
}
/** One view as the probe writes it (iOS: a `UIView` and its layer; a label's text). */
export interface NativeView {
  class: string
  /** The box around the view as transformed, in its superview. */
  frame: number[]
  /** The view's own size (`bounds`) and its centre in its superview. */
  bounds: number[]
  center: number[]
  alpha: number
  backgroundColor?: NativeColor
  /** iOS: the view's layer (Android writes `android` instead). */
  layer: NativeLayer
  text?: {
    pointSize: number
    /** iOS: `UIFont.Weight` (−1…1). */
    weight: number
    /** Android: the typeface's CSS weight (100…900). */
    cssWeight?: number
    italic: boolean
    color: NativeColor
    alignment: number
  }
  children?: NativeView[]
  /** Android (packages/bench/android): what the `View` and nucss's box drawable hold. */
  android?: NativeAndroid
  /** On the view `read` was given: device pixels per point (iOS) / dp (Android), the grid frames are snapped to. */
  pixelScale?: number
  /** Android, on the view read: the device's API level. */
  apiLevel?: number
}

/** An Android view as the probe writes it; lengths in dp. */
interface NativeAndroid {
  /** NitroUI's own background (its `style` prop) and corner radius. */
  platform: { background?: NativeColor; cornerRadius?: number; clipToOutline: boolean }
  /** nucss's box drawable (`BoxSpec`): what it draws, colours resolved. */
  box: {
    background: NativeColor
    /** top, right, bottom, left */
    widths: number[]
    styles: string[]
    colors: NativeColor[]
    /** top-left, top-right, bottom-right, bottom-left: [x, y] */
    radii: number[][]
    shadows: { x: number; y: number; blur: number; spread: number; inset: boolean; color: NativeColor }[]
    layers: number
  } | null
  /** The animation matrix, row-major 3 x 3 (rows and columns x, y, w), from the view's top left. */
  matrix?: number[]
  /** `transform-origin` as the painter holds it (x, y, z from the top left); absent: the centre. */
  origin?: number[]
}

/** The properties `fromNative` reads; a check compares only these (the others have no native reading yet). */
export const NATIVE_PROPERTIES = new Set([
  'background-color', 'opacity', 'transform', 'transform-origin', 'box-shadow',
  'border-top-width', 'border-right-width', 'border-bottom-width', 'border-left-width',
  'border-top-style', 'border-right-style', 'border-bottom-style', 'border-left-style',
  'border-top-color', 'border-right-color', 'border-bottom-color', 'border-left-color',
  'border-top-left-radius', 'border-top-right-radius', 'border-bottom-right-radius', 'border-bottom-left-radius',
  'color', 'font-size', 'font-weight', 'font-style',
])

const nativeColor = (c: NativeColor): Color | undefined => (c && c.rgba.length === 4 ? fromSrgb(c.rgba) : undefined)
const shown = (c: Color | undefined): Color | undefined => (c === undefined || c.alpha === 0 ? undefined : c)
/** `UIFont.Weight` (−1…1) to CSS's 100…900: the nearest of UIKit's named weights. */
const UI_WEIGHTS: [number, number][] = [[-0.8, 100], [-0.6, 200], [-0.4, 300], [0, 400], [0.23, 500], [0.3, 600], [0.4, 700], [0.56, 800], [0.62, 900]]

/**
 * A view's values as the platform holds them, read by nuc-bench's probe: the third form beside `fromBrowser` and
 * `fromEngine`. iOS: the view's own layer for what NitroUI's props and the painter set there (opacity, background,
 * uniform border and radius, transform), and the layers the painter adds by name (`css.box.background`,
 * `css.box.border`, `css.box.shadows`). A value the painter draws in a form this reading doesn't take apart (a
 * per-side border, per-corner radii drawn as a path) is `opaque`: present, not compared.
 */
export function fromNative(v: NativeView, text: boolean): Values {
  if (v.android !== undefined) return fromAndroid(v, v.android, text)
  const out: Values = {}
  const set = (name: string, value: Value | undefined): void => {
    if (value !== undefined) out[name] = value
  }
  const l = v.layer
  const named = (name: string): NativeLayer | undefined => (l.layers ?? []).find((x) => x.name === name)
  const [width, height] = [v.bounds[2], v.bounds[3]]
  // `UIView.alpha` is its layer's opacity.
  if (Math.abs(l.opacity - 1) > 1e-6) set('opacity', number(l.opacity))
  const bg = named('css.box.background')
  set('background-color', shown(bg !== undefined ? nativeColor(bg.fill) : nativeColor(v.backgroundColor ?? l.background)))
  const border = named('css.box.border')
  if (border !== undefined) {
    // Drawn as pieces (BorderPieces: rings per colour, dashes and dots as their own shapes): which side has which
    // width, style and colour isn't taken apart from the shapes here.
    const opaque: Value = { kind: 'opaque', text: 'drawn as pieces (css.box.border)' }
    for (const side of SIDES) for (const part of ['width', 'style', 'color']) set(`border-${side}-${part}`, opaque)
  } else if (l.borderWidth > 0) {
    const color = nativeColor(l.borderColor)
    for (const side of SIDES) {
      set(`border-${side}-width`, number(l.borderWidth))
      set(`border-${side}-style`, keyword('solid'))
      set(`border-${side}-color`, color)
    }
  }
  if (bg !== undefined && l.cornerRadius === 0 && bg.pathCorners !== undefined) {
    // Radii drawn into the background's path: a corner the path doesn't fill is rounded, by how much isn't taken
    // apart here.
    CORNERS.forEach((corner, i) => {
      if (bg.pathCorners![i] === false) set(`border-${corner}-radius`, { kind: 'opaque', text: 'a path (css.box.background)' })
    })
  } else if (l.cornerRadius > 0) {
    // CACornerMask: minX minY 1, maxX minY 2, minX maxY 4, maxX maxY 8.
    const masked = l.maskedCorners === 0 ? 15 : l.maskedCorners
    const bits: Record<(typeof CORNERS)[number], number> = { 'top-left': 1, 'top-right': 2, 'bottom-left': 4, 'bottom-right': 8 }
    for (const corner of CORNERS) if ((masked & bits[corner]) !== 0) set(`border-${corner}-radius`, { kind: 'radius', h: l.cornerRadius, v: l.cornerRadius })
  }
  const shadows = named('css.box.shadows')
  if (shadows !== undefined && (shadows.layers ?? []).length > 0) {
    const w = width
    const list = (shadows.layers ?? []).map((s) => {
      const base = nativeColor(s.shadow.color)
      const color = base === undefined ? undefined : { ...base, alpha: base.alpha * s.shadow.opacity }
      const b = s.shadowPathBounds
      return {
        x: s.shadow.offset[0],
        y: s.shadow.offset[1],
        blur: s.shadow.radius * 2,
        spread: b === undefined ? 0 : (b[2] - w) / 2,
        inset: false,
        color,
      }
    })
    set('box-shadow', { kind: 'shadows', list: list.reverse() })
  }
  if (!isIdentity(l.transform)) {
    set('transform', { kind: 'matrix', m: l.transform })
    const [ax, ay] = l.anchor
    if (Math.abs(ax - 0.5) > 1e-6 || Math.abs(ay - 0.5) > 1e-6) set('transform-origin', { kind: 'numbers', list: [ax * width, ay * height, 0] })
  }
  if (text && v.text !== undefined) {
    set('color', nativeColor(v.text.color))
    set('font-size', number(v.text.pointSize))
    const nearest = UI_WEIGHTS.reduce((best, w) => (Math.abs(w[0] - v.text!.weight) < Math.abs(best[0] - v.text!.weight) ? w : best))
    set('font-weight', number(nearest[1]))
    if (v.text.italic) set('font-style', keyword('italic'))
  }
  return out
}

/**
 * {@link fromNative} for Android: the view's alpha, NitroUI's own background and corner radius, and what
 * nucss's box drawable draws (its resolved background, borders per side, radii, shadows), the animation matrix
 * as a flat transform around `transform-origin`, a text's size, CSS weight, italics and colour.
 */
function fromAndroid(v: NativeView, a: NativeAndroid, text: boolean): Values {
  const out: Values = {}
  const set = (name: string, value: Value | undefined): void => {
    if (value !== undefined) out[name] = value
  }
  const [width, height] = [v.bounds[2], v.bounds[3]]
  if (Math.abs(v.alpha - 1) > 1e-6) set('opacity', number(v.alpha))
  const box = a.box
  set('background-color', shown(nativeColor(box?.background ?? a.platform.background ?? null)))
  if (box !== null) {
    SIDES.forEach((side, i) => {
      const style = box.styles[i]
      if (box.widths[i] <= 0 || style === 'none' || style === 'hidden') return
      set(`border-${side}-width`, number(box.widths[i]))
      set(`border-${side}-style`, keyword(style))
      set(`border-${side}-color`, nativeColor(box.colors[i]))
    })
    box.radii.forEach(([h, r], i) => {
      if (h > 0 && r > 0) set(`border-${CORNERS[i]}-radius`, { kind: 'radius', h, v: r })
    })
    if (box.shadows.length > 0) {
      set('box-shadow', { kind: 'shadows', list: box.shadows.map((s) => ({ x: s.x, y: s.y, blur: s.blur, spread: s.spread, inset: s.inset, color: nativeColor(s.color) })) })
    }
  } else if ((a.platform.cornerRadius ?? 0) > 0) {
    const r = a.platform.cornerRadius!
    for (const corner of CORNERS) set(`border-${corner}-radius`, { kind: 'radius', h: r, v: r })
  }
  if (a.matrix !== undefined) {
    // The view's matrix is around its top left: around the origin it is T(-o) · P · T(o).
    const [ox, oy] = a.origin ?? [width / 2, height / 2]
    const p = a.matrix
    const at = (r: number, c: number): number => p[r * 3 + c]
    // T(-o) · P
    const q = [0, 1, 2].map((r) => [0, 1, 2].map((c) => at(r, c) - (r === 0 ? ox : r === 1 ? oy : 0) * at(2, c)))
    // · T(o)
    const plane = q.map((row) => [row[0], row[1], row[0] * ox + row[1] * oy + row[2]])
    const m = [...IDENTITY]
    // Rows / columns x, y, w of the plane are rows / columns 0, 1, 3 of the 4 x 4 (column-major).
    const index = [0, 1, 3]
    index.forEach((r, i) => index.forEach((c, j) => (m[c * 4 + r] = plane[i][j])))
    if (!isIdentity(m)) {
      set('transform', { kind: 'matrix', m, flat: true })
      if (a.origin !== undefined && (Math.abs(ox - width / 2) > 0.01 || Math.abs(oy - height / 2) > 0.01 || (a.origin[2] ?? 0) !== 0)) {
        set('transform-origin', { kind: 'numbers', list: [ox, oy, a.origin[2] ?? 0] })
      }
    }
  }
  if (text && v.text !== undefined) {
    set('color', nativeColor(v.text.color))
    set('font-size', number(v.text.pointSize))
    set('font-weight', number(v.text.cssWeight ?? 400))
    if (v.text.italic) set('font-style', keyword('italic'))
  }
  return out
}

/** A view's frame as layout gave it (before its transform): x, y relative to its superview, its own size. */
export function nativeFrame(v: NativeView): [number, number, number, number] {
  // Android: a view's left, top and size are its layout box (its matrix doesn't move them).
  if (v.android !== undefined) return [v.frame[0], v.frame[1], v.frame[2], v.frame[3]]
  const [ax, ay] = v.layer.anchor
  const [w, h] = [v.bounds[2], v.bounds[3]]
  return [v.center[0] - ax * w, v.center[1] - ay * h, w, h]
}

/** `expected` (Chrome's, or the engine's) narrowed to what `fromNative` reads. */
export function nativelyRead(expected: Values): Values {
  return Object.fromEntries(Object.entries(expected).filter(([name]) => NATIVE_PROPERTIES.has(name)))
}

// ---- Comparison ----

export interface Tolerance {
  /** Lengths, px. */
  length: number
  /** A colour channel or alpha, of 1. */
  channel: number
  /** A unitless number (opacity, a matrix entry that is not a translation, an `em` multiple). */
  ratio: number
}
/** A colour sent as 8 bits per channel is within half a step; a second half for the conversions on the way. */
export const DEFAULT_TOLERANCE: Tolerance = { length: 0.05, channel: 1.01 / 255, ratio: 0.002 }

export interface Difference {
  property: string
  /** `undefined`: the side has the property's initial value (or the platform's default). */
  expected: Value | undefined
  actual: Value | undefined
  /** `uncompared`: both sides declare it, in a form this module cannot compare. */
  verdict: 'differs' | 'uncompared'
}

function sameColor(a: Color, b: Color, tolerance: Tolerance): boolean {
  if (Math.abs(a.alpha - b.alpha) > tolerance.channel) return false
  if (a.alpha <= tolerance.channel && b.alpha <= tolerance.channel) return true
  const space = a.space ?? b.space ?? 'srgb'
  const [x, y] = [encoded(a, space), encoded(b, space)]
  return x.every((channel, i) => Math.abs(channel - y[i]) <= tolerance.channel)
}

/** The entries of a column-major 4 x 4 in rows and columns x, y, w: what a flat (plane z = 0) matrix holds. */
const FLAT_ENTRIES = new Set([0, 1, 3, 4, 5, 7, 12, 13, 15])

function same(a: Value, b: Value, tolerance: Tolerance): boolean | 'uncompared' {
  if (a.kind === 'opaque' || b.kind === 'opaque') return 'uncompared'
  if (a.kind !== b.kind) return false
  switch (a.kind) {
    case 'number': {
      const other = b as typeof a
      return Math.abs(a.value - other.value) <= Math.max(tolerance.length, tolerance.ratio)
    }
    case 'keyword':
      return a.value === (b as typeof a).value
    case 'color':
      return sameColor(a, b as Color, tolerance)
    case 'radius': {
      const other = b as typeof a
      return Math.abs(a.h - other.h) <= tolerance.length && Math.abs(a.v - other.v) <= tolerance.length
    }
    case 'shadows': {
      const other = b as typeof a
      return (
        a.list.length === other.list.length &&
        a.list.every((shadow, i) => {
          const o = other.list[i]
          const lengths = (['x', 'y', 'blur', 'spread'] as const).every((key) => Math.abs(shadow[key] - o[key]) <= tolerance.length)
          const colors = shadow.color !== undefined && o.color !== undefined && sameColor(shadow.color, o.color, tolerance)
          return lengths && shadow.inset === o.inset && colors
        })
      )
    }
    case 'filters': {
      const other = b as typeof a
      return (
        a.list.length === other.list.length &&
        a.list.every((filter, i) => {
          const o = other.list[i]
          const lengths = filter.name === 'blur' || filter.name === 'drop-shadow'
          const amounts = filter.amounts.length === o.amounts.length && filter.amounts.every((amount, j) => Math.abs(amount - o.amounts[j]) <= (lengths ? tolerance.length : tolerance.ratio))
          const colors = filter.color === undefined ? o.color === undefined : o.color !== undefined && sameColor(filter.color, o.color, tolerance)
          return filter.name === o.name && amounts && colors
        })
      )
    }
    case 'numbers': {
      const other = b as typeof a
      return a.list.length === other.list.length && a.list.every((n, i) => Math.abs(n - other.list[i]) <= tolerance.length)
    }
    case 'matrix': {
      const other = b as typeof a
      // Entries 12-14 are the translation, in px. A flat matrix knows the plane z = 0 only.
      const plane = a.flat === true || other.flat === true ? FLAT_ENTRIES : undefined
      return a.m.every((entry, i) => plane?.has(i) === false || Math.abs(entry - other.m[i]) <= (i >= 12 && i <= 14 ? tolerance.length : tolerance.ratio))
    }
    case 'length': {
      const other = b as typeof a
      if (a.px !== undefined && other.px !== undefined) return Math.abs(a.px - other.px) <= tolerance.length
      if (a.em !== undefined && other.em !== undefined) return Math.abs(a.em - other.em) <= tolerance.ratio
      return 'uncompared'
    }
  }
}

/** Where `actual` is not `expected`; empty when every compared property is the same. */
export function differences(expected: Values, actual: Values, tolerance: Tolerance = DEFAULT_TOLERANCE): Difference[] {
  const found: Difference[] = []
  for (const property of new Set([...Object.keys(expected), ...Object.keys(actual)])) {
    const [e, a] = [expected[property], actual[property]]
    if (e === undefined || a === undefined) {
      found.push({ property, expected: e, actual: a, verdict: 'differs' })
      continue
    }
    const verdict = same(e, a, tolerance)
    if (verdict === true) continue
    found.push({ property, expected: e, actual: a, verdict: verdict === false ? 'differs' : 'uncompared' })
  }
  return found
}

/** A value for a report: short, with the numbers rounded. */
export function show(value: Value | undefined): string {
  if (value === undefined) return 'initial'
  const r = (n: number): string => String(Math.round(n * 1000) / 1000)
  switch (value.kind) {
    case 'number':
      return r(value.value)
    case 'keyword':
      return value.value
    case 'color': {
      const space = value.space ?? 'srgb'
      return `${space}(${encoded(value, space).map(r).join(' ')} / ${r(value.alpha)})`
    }
    case 'radius':
      return value.h === value.v ? r(value.h) : `${r(value.h)} ${r(value.v)}`
    case 'shadows':
      return value.list.map((s) => `${s.inset ? 'inset ' : ''}${r(s.x)} ${r(s.y)} ${r(s.blur)} ${r(s.spread)} ${show(s.color)}`).join(', ')
    case 'filters':
      return value.list.map((f) => `${f.name}(${f.amounts.map(r).join(' ')}${f.color === undefined ? '' : ` ${show(f.color)}`})`).join(' ')
    case 'numbers':
      return value.list.map(r).join(' ')
    case 'matrix':
      return `matrix3d(${value.m.map(r).join(' ')})`
    case 'length':
      return value.px !== undefined ? `${r(value.px)}px` : `${r(value.em ?? Number.NaN)}em`
    case 'opaque':
      return value.text.length > 80 ? `${value.text.slice(0, 77)}...` : value.text
  }
}

/**
 * The frame a view gets for the layout box `[x, y, width, height]` (relative to its parent, whose unrounded position
 * from the layout's root is `parentAbs`) on a grid of `scale` device pixels per point: the engine's snapping
 * (crates/nucss-engine/src/apply.rs `snap`, Yoga's rule for a box that is not a text) — the position rounded
 * to the grid, the size the difference of the rounded edges. A view sits on whole device pixels, so on a density
 * like 2.8125 a 10 pt box at 10 pt reads back as 9.956 pt; Chrome keeps the layout box and snaps when it paints.
 * `text`: a measured view (a text, a text field) styled by CSS — its position floored, its size its own rounded up.
 */
export function snappedFrame(
  frame: readonly number[],
  scale: number,
  { parentAbs = [0, 0], text = false }: { parentAbs?: readonly [number, number]; text?: boolean } = {},
): [number, number, number, number] {
  const [x, y, w, h] = frame as [number, number, number, number]
  if (!(scale > 0)) return [x, y, w, h]
  // Yoga's `roundValueToPixelGrid` in device pixels (apply.rs `round`): a fraction within 1e-4 of 0, 1 or ½ counts as it.
  const near = (a: number, b: number) => Math.abs(a - b) < 0.0001
  const pixel = (v: number) => {
    const scaled = v * scale
    const fraction = scaled - Math.floor(scaled)
    if (near(fraction, 0)) return Math.floor(scaled)
    if (near(fraction, 1)) return Math.floor(scaled) + 1
    if (text) return Math.floor(scaled)
    return fraction > 0.5 || near(fraction, 0.5) ? Math.floor(scaled) + 1 : Math.floor(scaled)
  }
  const round = (v: number) => pixel(v) / scale
  // A text styled by CSS keeps the size it measured, rounded up to the pixel, wherever it is (apply.rs `up`).
  const up = (extent: number) => {
    const scaled = extent * scale
    return (near(Math.round(scaled), scaled) ? Math.round(scaled) : Math.ceil(scaled)) / scale
  }
  const size = (start: number, extent: number) => (text ? up(extent) : (pixel(start + extent) - pixel(start)) / scale)
  return [round(x), round(y), size(parentAbs[0] + x, w), size(parentAbs[1] + y, h)]
}

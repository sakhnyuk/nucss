// The values JS reads (`useCSSVariable`, docs/JS-VALUES.md) against Chrome: for root custom properties of every kind,
// at two window sizes and both color schemes, the engine's typed value (`nuc_root_value`) equals what Chrome computes
// for the same CSS on `document.documentElement`.
//
//   conformance/build-providers.sh && cd conformance/css && bun root-values.ts
//
// - a color: Chrome's computed `color` of an element with `color: var(--x)`, as sRGB through a canvas's `fillStyle`
//   (1 / 255 a channel);
// - a length or a number: Chrome's computed `margin-left` of an element with `margin-left: var(--x)` (0.05 px; a
//   property that takes negative lengths), or for a bare number the custom property's own value;
// - text: Chrome's `getPropertyValue`, white space normalized as the engine serializes.
// - `useColorScheme`: `nuc_dark` against `matchMedia('(prefers-color-scheme: dark)')`.
//
// Platform roles are left out (they are the platform's colors, not a browser's). Chrome's page has
// `:root { color-scheme: light dark }`: nucss follows the app's appearance without it (a native default), and
// Chrome's `light-dark()` would stay light. Exit status 1 when a value differs.
import { dlopen, ptr, toArrayBuffer, CString, type Pointer } from 'bun:ffi'
import { compile } from '../../packages/nitro-ui/bundler/compiler'
import { Browser } from './cdp'
import { CSS_DYLIB } from './engine'

const SHEET = `
:root {
  --hex: #5b8def;
  --hex-alpha: #5b8def80;
  --named: rebeccapurple;
  --rgb: rgb(10 20 30 / 40%);
  --hsl: hsl(200 50% 40%);
  --oklch: oklch(0.7 0.1 200);
  --mix: color-mix(in oklch, #5b8def 40%, white);
  --relative: rgb(from #5b8def r g b / 50%);
  --ink: light-dark(#111, #eee);
  --transparent: transparent;
  --px: 16px;
  --rem: 1.5rem;
  --em: 2em;
  --vw: 10vw;
  --vh: 5vh;
  --calc: calc(1rem + 10vw - 4px);
  --min: min(100px, 20vw);
  --clamp: clamp(10px, 5vw, 30px);
  --zero: 0;
  --number: 3;
  --decimal: 1.25;
  --negative: -12px;
  --weight: bold;
  --family: "Inter", sans-serif;
  --list: a, b c;
  --pct: 50%;
  --ident: auto;
  --function: translate(10px, 20px);
}
@media (min-width: 600px) { :root { --cols: 3; --layout: wide; } }
@media (max-width: 599px) { :root { --cols: 1; --layout: narrow; } }
@media (prefers-color-scheme: dark) { :root { --scheme-gap: 12px; } }
`
const NAMES = [...SHEET.matchAll(/(--[\w-]+):/g)].map((m) => m[1]!).filter((n, i, all) => all.indexOf(n) === i)
const ENVIRONMENTS = [
  { width: 390, height: 844, dark: false },
  { width: 390, height: 844, dark: true },
  { width: 800, height: 600, dark: false },
  { width: 800, height: 600, dark: true },
]

const engine = dlopen(CSS_DYLIB, {
  nuc_set_stylesheet: { args: ['ptr', 'usize'], returns: 'i32' },
  nuc_set_environment: { args: ['f32', 'f32', 'bool', 'f32', 'f32', 'f32', 'f32', 'f32'], returns: 'void' },
  nuc_root_value: { args: ['ptr', 'usize', 'ptr', 'ptr', 'ptr', 'ptr'], returns: 'i32' },
  nuc_dark: { args: [], returns: 'bool' },
}).symbols

type Value = { kind: 'none' } | { kind: 'color'; rgba: number[] } | { kind: 'number'; value: number } | { kind: 'text'; text: string }

function engineValue(name: string): Value {
  const bytes = new TextEncoder().encode(name)
  const rgba = new Uint32Array(1)
  const number = new Float64Array(1)
  const text = new BigUint64Array(1)
  const length = new BigUint64Array(1)
  const kind = engine.nuc_root_value(ptr(bytes), bytes.length, ptr(rgba), ptr(number), ptr(text), ptr(length))
  switch (kind) {
    case 1: {
      const c = rgba[0]!
      return { kind: 'color', rgba: [c >>> 24, (c >>> 16) & 255, (c >>> 8) & 255, c & 255] }
    }
    case 2:
      return { kind: 'number', value: number[0]! }
    case 3: {
      const raw = new Uint8Array(toArrayBuffer(Number(text[0]!) as Pointer, 0, Number(length[0]!)))
      return { kind: 'text', text: new TextDecoder().decode(raw) }
    }
    default:
      return { kind: 'none' }
  }
}

/** A canvas's `fillStyle` (`#rrggbb` or `rgba(…)`), or `color(srgb …)`, to 8-bit RGBA. */
function chromeColor(text: string): number[] | undefined {
  const hex = text.match(/^#([0-9a-f]{6})$/)
  if (hex) return [0, 2, 4].map((k) => parseInt(hex[1]!.slice(k, k + 2), 16)).concat(255)
  const m = text.match(/^rgba?\(([^)]+)\)$/)
  if (m) {
    const parts = m[1]!.split(/[ ,/]+/).filter(Boolean).map(Number)
    return [parts[0]!, parts[1]!, parts[2]!, Math.round((parts[3] ?? 1) * 255)]
  }
  const s = text.match(/^color\(srgb ([^)]+)\)$/)
  if (s) {
    const parts = s[1]!.split(/[ /]+/).filter(Boolean).map(Number)
    return [parts[0]! * 255, parts[1]! * 255, parts[2]! * 255, (parts[3] ?? 1) * 255].map(Math.round)
  }
  return undefined
}

/** White space as the engine serializes: one space between components, none before a comma, `, ` after one. */
function normalize(text: string): string {
  return text.trim().replace(/\s+/g, ' ').replace(/\s*,\s*/g, ', ').replace(/\(\s+/g, '(').replace(/\s+\)/g, ')')
}

const compiled = compile([{ name: 'root.css', css: SHEET }])
if (!compiled.ok) throw new Error(compiled.errors.map((e) => e.text).join('\n'))
if (engine.nuc_set_stylesheet(ptr(compiled.bytes), compiled.bytes.length) !== 0) throw new Error('the engine refused the sheet')

const probes = NAMES.map((n, i) => `<div id="c${i}" style="position:absolute;color:var(${n})"></div><div id="w${i}" style="position:absolute;margin-left:var(${n})"></div>`).join('')
const html = `<!doctype html><html><head><style>:root { color-scheme: light dark; } ${SHEET}</style></head><body>${probes}</body></html>`

const browser = await Browser.launch()
let differ = 0
let compared = 0
try {
  console.log(`${await browser.version()}: ${NAMES.length} root custom properties × ${ENVIRONMENTS.length} environments`)
  for (const env of ENVIRONMENTS) {
    const page = await browser.newPage(env)
    await page.setContent(html)
    engine.nuc_set_environment(env.width, env.height, env.dark, 1, 0, 0, 0, 0)
    const chrome = await page.evaluate<{ value: string; color: string; width: string; colorOk: boolean; widthOk: boolean }[]>(
      `${JSON.stringify(NAMES)}.map((n, i) => {
        const root = getComputedStyle(document.documentElement)
        const c = document.getElementById('c' + i), w = document.getElementById('w' + i)
        const sheet = (prop, v) => CSS.supports(prop, v)
        const value = root.getPropertyValue(n)
        const ctx = document.createElement('canvas').getContext('2d')
        ctx.fillStyle = '#000'
        ctx.fillStyle = getComputedStyle(c).color
        return { value, color: ctx.fillStyle, width: getComputedStyle(w).marginLeft,
          colorOk: value.trim() !== '' && sheet('color', value),
          widthOk: value.trim() !== '' && /[0-9]/.test(value) && sheet('margin-left', value) }
      })`,
    )
    const label = `${env.width}x${env.height} ${env.dark ? 'dark' : 'light'}`
    const dark = await page.evaluate<boolean>(`matchMedia('(prefers-color-scheme: dark)').matches`)
    if (dark !== engine.nuc_dark()) {
      differ++
      console.log(`DIFFERS ${label} prefers-color-scheme: Chrome ${dark}, engine ${engine.nuc_dark()}`)
    }
    NAMES.forEach((name, i) => {
      const c = chrome[i]!
      const ours = engineValue(name)
      let expected: Value
      if (c.value.trim() === '') expected = { kind: 'none' }
      else if (c.colorOk) expected = { kind: 'color', rgba: chromeColor(c.color) ?? [] }
      else if (/^-?[\d.]+$/.test(c.value.trim())) expected = { kind: 'number', value: Number(c.value.trim()) }
      else if (c.widthOk && c.width.endsWith('px') && !c.value.includes('%')) expected = { kind: 'number', value: parseFloat(c.width) }
      else expected = { kind: 'text', text: normalize(c.value) }
      compared++
      const same =
        expected.kind === ours.kind &&
        (expected.kind === 'none' ||
          (expected.kind === 'color' && ours.kind === 'color' && expected.rgba.every((v, k) => Math.abs(v - ours.rgba[k]!) <= 1)) ||
          (expected.kind === 'number' && ours.kind === 'number' && Math.abs(expected.value - ours.value) <= 0.05) ||
          (expected.kind === 'text' && ours.kind === 'text' && expected.text === ours.text))
      if (!same) {
        differ++
        console.log(`DIFFERS ${label} ${name}: Chrome ${JSON.stringify(expected)}, engine ${JSON.stringify(ours)}`)
      }
    })
    await page.close()
  }
  console.log(`${compared - differ} of ${compared} the same`)
} finally {
  await browser.close()
}
process.exit(differ === 0 ? 0 : 1)

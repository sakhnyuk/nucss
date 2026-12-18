// Per-node computed custom properties and inline custom properties (`nuc_node_set_var`, `nuc_node_value`)
// against Chrome: compares our engine's values on parent and child nodes against Chrome's `getComputedStyle(el)`
// across inline overrides, inheritance, `!important`, `@property` (`inherits: false`, typed syntax), local
// themes (`color-scheme`, `light-dark()`), `em`, `currentcolor`, `@media`, ancestor class changes, and removal.
//
//   conformance/build-providers.sh && cd conformance/css && bun node-values.ts
//
// Exit status 1 when any value differs from Chrome.
import { dlopen, ptr, toArrayBuffer, type Pointer } from 'bun:ffi'
import { compile } from '../../packages/nitro-ui/bundler/compiler'
import { Browser } from './cdp'
import { CSS_DYLIB } from './engine'

const SHEET = `
@property --typed-len {
  syntax: '<length>';
  inherits: true;
  initial-value: 10px;
}
@property --no-inh {
  syntax: '<length>';
  inherits: false;
  initial-value: 6px;
}
@property --typed-color {
  syntax: '<color>';
  inherits: true;
  initial-value: #112233;
}
@property --typed-num {
  syntax: '<number>';
  inherits: true;
  initial-value: 1;
}

:root {
  --root: 8px;
  --accent: #0055ff;
  --imp: 12px;
  --scheme: light-dark(#111111, #eeeeee);
}

.parent {
  --inh: #22aa44;
  --over: 20px;
  --typed-len: 1.5rem;
  font-size: 16px;
  color: #334455;
}

.parent.ocean {
  --accent: #00aacc;
  --inh: #0088aa;
}

.parent.dark-theme {
  color-scheme: dark;
  --scheme: light-dark(#111111, #eeeeee);
}

.child.a.b {
  --over: 30px;
  --imp: 44px !important;
  --em-len: 2em;
  --curr: currentcolor;
  font-size: 24px;
  color: #aa2233;
}

@media (min-width: 600px) {
  .parent { --media: 32px; }
}
@media (max-width: 599px) {
  .parent { --media: 14px; }
}
`

const NAMES = [
  '--root',
  '--accent',
  '--inh',
  '--over',
  '--imp',
  '--scheme',
  '--typed-len',
  '--no-inh',
  '--typed-color',
  '--typed-num',
  '--em-len',
  '--curr',
  '--media',
  '--dyn',
]

const ENVIRONMENTS = [
  { width: 390, height: 844, dark: false },
  { width: 800, height: 600, dark: true },
]

interface Step {
  label: string
  parentClass: string
  childClass: string
  parentVars: Record<string, string | null>
  childVars: Record<string, string | null>
}

const STEPS: Step[] = [
  {
    label: 'initial',
    parentClass: 'parent',
    childClass: 'child a b',
    parentVars: { '--dyn': '18px', '--no-inh': '28px', '--typed-len': '2em', '--typed-color': '#ff6600', '--typed-num': '2.5' },
    childVars: { '--over': '77px', '--imp': '99px' },
  },
  {
    label: 'local-theme-ocean-and-dark',
    parentClass: 'parent ocean dark-theme',
    childClass: 'child a b',
    parentVars: { '--typed-len': 'not-a-length', '--dyn': 'calc(1rem + 10px)' },
    childVars: { '--over': '4em', '--dyn': null },
  },
  {
    label: 'remove-inline-vars',
    parentClass: 'parent',
    childClass: 'child a b',
    parentVars: { '--dyn': null, '--no-inh': null, '--typed-len': null, '--typed-color': null, '--typed-num': null },
    childVars: { '--over': null, '--imp': null },
  },
]

const engine = dlopen(CSS_DYLIB, {
  NLCreate: { args: ['f32'], returns: 'ptr' },
  NLDestroy: { args: ['ptr'], returns: 'void' },
  NLAppendChild: { args: ['ptr', 'ptr'], returns: 'void' },
  NLSolve: { args: ['ptr', 'f32', 'f32'], returns: 'void' },
  nuc_set_stylesheet: { args: ['ptr', 'usize'], returns: 'i32' },
  nuc_set_environment: { args: ['f32', 'f32', 'bool', 'f32', 'f32', 'f32', 'f32', 'f32'], returns: 'void' },
  nuc_node_set_element: { args: ['ptr', 'u16'], returns: 'void' },
  nuc_node_set_class_name: { args: ['ptr', 'ptr', 'usize'], returns: 'void' },
  nuc_node_set_var: { args: ['ptr', 'ptr', 'usize', 'ptr', 'usize'], returns: 'bool' },
  nuc_node_value: { args: ['ptr', 'ptr', 'usize', 'ptr', 'ptr', 'ptr', 'ptr'], returns: 'i32' },
}).symbols

type Value = { kind: 'none' } | { kind: 'color'; rgba: number[] } | { kind: 'number'; value: number } | { kind: 'text'; text: string }

const enc = new TextEncoder()
const dec = new TextDecoder()

function setClass(node: Pointer, cls: string) {
  const b = enc.encode(cls)
  engine.nuc_node_set_class_name(node, b.length ? ptr(b) : null, b.length)
}

function setVar(node: Pointer, name: string, value: string | null) {
  const nb = enc.encode(name)
  if (value === null || value === '') {
    engine.nuc_node_set_var(node, ptr(nb), nb.length, null, 0)
  } else {
    const vb = enc.encode(value)
    engine.nuc_node_set_var(node, ptr(nb), nb.length, ptr(vb), vb.length)
  }
}

function engineValue(node: Pointer, name: string): Value {
  const bytes = enc.encode(name)
  const rgba = new Uint32Array(1)
  const number = new Float64Array(1)
  const text = new BigUint64Array(1)
  const length = new BigUint64Array(1)
  const kind = engine.nuc_node_value(node, ptr(bytes), bytes.length, ptr(rgba), ptr(number), ptr(text), ptr(length))
  switch (kind) {
    case 1: {
      const c = rgba[0]!
      return { kind: 'color', rgba: [c >>> 24, (c >>> 16) & 255, (c >>> 8) & 255, c & 255] }
    }
    case 2:
      return { kind: 'number', value: number[0]! }
    case 3: {
      const raw = new Uint8Array(toArrayBuffer(Number(text[0]!) as Pointer, 0, Number(length[0]!)))
      return { kind: 'text', text: dec.decode(raw) }
    }
    default:
      return { kind: 'none' }
  }
}

function chromeColor(text: string): number[] | undefined {
  const hex = text.match(/^#([0-9a-f]{6})$/)
  if (hex) return [0, 2, 4].map((k) => parseInt(hex[1]!.slice(k, k + 2), 16)).concat(255)
  const m = text.match(/^rgba?\(([^)]+)\)$/)
  if (m) {
    const parts = m[1]!.split(/[ ,/]+/).filter(Boolean).map(Number)
    return [parts[0]!, parts[1]!, parts[2]!, Math.round((parts[3] ?? 1) * 255)]
  }
  return undefined
}

function normalize(text: string): string {
  return text.trim().replace(/\s+/g, ' ').replace(/\s*,\s*/g, ', ').replace(/\(\s+/g, '(').replace(/\s+\)/g, ')')
}

const compiled = compile([{ name: 'node-values.css', css: SHEET }])
if (!compiled.ok) throw new Error(compiled.errors.map((e) => e.text).join('\n'))
if (engine.nuc_set_stylesheet(ptr(compiled.bytes), compiled.bytes.length) !== 0) throw new Error('engine refused sheet')

const html = `<!doctype html><html><head><style>:root { color-scheme: light dark; } ${SHEET}</style></head><body>
  <div id="parent"><div id="child"></div></div>
</body></html>`

const browser = await Browser.launch()
let differ = 0
let compared = 0

try {
  console.log(`${await browser.version()}: ${NAMES.length} vars × 2 nodes × ${STEPS.length} steps × ${ENVIRONMENTS.length} environments`)
  for (const env of ENVIRONMENTS) {
    const page = await browser.newPage(env)
    await page.setContent(html)
    engine.nuc_set_environment(env.width, env.height, env.dark, 1, 0, 0, 0, 0)

    const root = engine.NLCreate(1) as Pointer
    const parent = engine.NLCreate(1) as Pointer
    const child = engine.NLCreate(1) as Pointer
    engine.nuc_node_set_element(parent, 1)
    engine.nuc_node_set_element(child, 1)
    engine.NLAppendChild(parent, child)
    engine.NLAppendChild(root, parent)

    for (const step of STEPS) {
      setClass(parent, step.parentClass)
      setClass(child, step.childClass)
      for (const [k, v] of Object.entries(step.parentVars)) setVar(parent, k, v)
      for (const [k, v] of Object.entries(step.childVars)) setVar(child, k, v)
      engine.NLSolve(root, env.width, env.height)

      const chrome = await page.evaluate<
        Record<'parent' | 'child', { value: string; color: string; width: string; colorOk: boolean; widthOk: boolean }[]>
      >(`(() => {
        const p = document.getElementById('parent')
        const c = document.getElementById('child')
        p.className = ${JSON.stringify(step.parentClass)}
        c.className = ${JSON.stringify(step.childClass)}
        for (const [k, v] of Object.entries(${JSON.stringify(step.parentVars)})) p.style.setProperty(k, v ?? '')
        for (const [k, v] of Object.entries(${JSON.stringify(step.childVars)})) c.style.setProperty(k, v ?? '')

        const read = (el) => ${JSON.stringify(NAMES)}.map((n) => {
          const cs = getComputedStyle(el)
          const value = cs.getPropertyValue(n)
          const probe = document.createElement('div')
          probe.style.position = 'absolute'
          // Substitute the element's own computed custom property value directly so
          // inherits: false is evaluated on el rather than the probe child.
          probe.style.color = value
          probe.style.marginLeft = value
          el.appendChild(probe)
          const pcs = getComputedStyle(probe)
          const ctx = document.createElement('canvas').getContext('2d')
          ctx.fillStyle = '#000'
          ctx.fillStyle = pcs.color
          const color = ctx.fillStyle
          const width = pcs.marginLeft
          probe.remove()
          const colorOk = value.trim() !== '' && CSS.supports('color', value)
          const widthOk = value.trim() !== '' && /[0-9]/.test(value) && CSS.supports('margin-left', value)
          return { value, color, width, colorOk, widthOk }
        })
        return { parent: read(p), child: read(c) }
      })()`)

      for (const [role, node] of [
        ['parent', parent],
        ['child', child],
      ] as const) {
        NAMES.forEach((name, i) => {
          const c = chrome[role][i]!
          const ours = engineValue(node, name)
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
            console.log(`DIFFERS ${env.width}x${env.height} ${env.dark ? 'dark' : 'light'} ${step.label} ${role} ${name}: Chrome ${JSON.stringify(expected)}, engine ${JSON.stringify(ours)}`)
          }
        })
      }
    }

    engine.NLDestroy(child)
    engine.NLDestroy(parent)
    engine.NLDestroy(root)
    await page.close()
  }
  console.log(`${compared - differ} of ${compared} the same`)
} finally {
  await browser.close()
}
process.exit(differ === 0 ? 0 : 1)

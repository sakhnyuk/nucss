// What is checked: every class of Tailwind's own list, an arbitrary value for every functional utility that
// takes one, and every variant, each with the facts the checks need (the CSS Tailwind writes for it alone, the
// properties that CSS declares, the family it belongs to). Nothing here is a hand-picked list of utilities.
//
// Tailwind is the one packages/tailwind is pinned to, configured as that package documents it
// (`@import "@nucss/tailwind"`: theme, border-box base, utilities, the platform variants; no preflight).
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { resolve } from 'node:path'

export const PACKAGE = resolve(import.meta.dir, '../../../packages/tailwind')
/** The app's Tailwind entry, as a file in the package's folder would write it; nothing is scanned. */
export const INPUT = '@import "./index.css" source(none);\n'
const require = createRequire(resolve(PACKAGE, 'package.json'))

interface TailwindNode {
  compile(css: string, options: { base: string; onDependency(path: string): void }): Promise<{ build(candidates: string[]): string }>
  __unstable__loadDesignSystem(css: string, options: { base: string }): Promise<DesignSystem>
}
interface DesignSystem {
  getClassList(): [string, { modifiers: string[] }][]
  getVariants(): { name: string; values: string[]; isArbitrary: boolean; hasDash: boolean }[]
  parseCandidate(candidate: string): Iterable<{ kind: 'static' | 'functional' | 'arbitrary'; root?: string }>
  candidatesToCss(candidates: string[]): (string | null)[]
}

export interface Entry {
  /** The class as an author writes it. */
  cls: string
  kind: 'utility' | 'arbitrary' | 'variant'
  /** Tailwind's utility root for a functional utility (`bg`, `border-x`), the property a static one sets, the variant's name. */
  family: string
  category: string
  /** Tailwind's CSS for the class alone, without the theme. */
  css: string
  /** The properties its rules declare, custom ones (`--tw-…`) apart. */
  properties: string[]
  customs: string[]
  /** A rule of it selects other elements than the one that has the class (`space-x-4`, `divide-y`, `*:`). */
  selectsOthers: boolean
}

/** Tailwind's documentation groups, by the property a utility sets. The first pattern that matches wins. */
const CATEGORIES: [RegExp, string][] = [
  [/^(fill|stroke)/, 'SVG'],
  [/^(forced-color-adjust)$/, 'Accessibility'],
  [/^(border-collapse|border-spacing|table-layout|caption-side)$/, 'Tables'],
  [/^(transition|animation)/, 'Transitions & Animation'],
  [/^(transform|translate|rotate|scale|perspective|backface-visibility)/, 'Transforms'],
  [/^(filter|backdrop-filter)$/, 'Filters'],
  [/^(box-shadow|opacity|mix-blend-mode|background-blend-mode|text-shadow|mask)/, 'Effects'],
  [/^(border|outline|.*-radius$)/, 'Borders'],
  [/^background/, 'Backgrounds'],
  [/^(accent-color|appearance|caret-color|color-scheme|cursor|field-sizing|pointer-events|resize|scroll|touch-action|user-select|-webkit-user-select|will-change|scrollbar)/, 'Interactivity'],
  [/^(font|letter-spacing|line-height|-webkit-line-clamp|line-clamp|list-style|text|color$|vertical-align|white-space|word-break|overflow-wrap|hyphens|-webkit-hyphens|content$|tab-size|-webkit-font-smoothing|-moz-osx-font-smoothing)/, 'Typography'],
  [/^(flex|grid|gap|row-gap|column-gap|justify|align|place|order$)/, 'Flexbox & Grid'],
  [/^(padding|margin)/, 'Spacing'],
  [/^(width|height|min-|max-|inline-size|block-size|aspect-ratio)/, 'Sizing'],
  [/./, 'Layout'],
]

/** Custom properties that only say something through another utility: the family that utility belongs to. */
const CUSTOM_FAMILIES: [RegExp, string, string][] = [
  [/^--tw-(ring|inset-ring|shadow|inset-shadow)/, 'box-shadow', 'Effects'],
  [/^--tw-(drop-shadow|blur|brightness|contrast|grayscale|hue-rotate|invert|saturate|sepia)/, 'filter', 'Filters'],
  [/^--tw-backdrop/, 'backdrop-filter', 'Filters'],
  [/^--tw-gradient/, 'background-image', 'Backgrounds'],
  [/^--tw-(translate|rotate|skew|scale)/, 'transform', 'Transforms'],
  [/^--tw-(space|divide)/, 'margin', 'Spacing'],
  [/^--tw-(text-shadow)/, 'text-shadow', 'Effects'],
  [/^--tw-(mask)/, 'mask-image', 'Effects'],
  [/^--tw-(font|leading|tracking|ordinal|slashed-zero|numeric)/, 'font', 'Typography'],
  [/^--tw-(ease|duration)/, 'transition', 'Transitions & Animation'],
]

function facts(css: string): Pick<Entry, 'properties' | 'customs' | 'selectsOthers'> {
  const properties = new Set<string>()
  const customs = new Set<string>()
  let selectsOthers = false
  // `@property` blocks describe a custom property; their descriptors are not declarations of the class.
  const body = css.replace(/@property[^{]*\{[^}]*\}/g, '')
  for (const line of body.split('\n')) {
    const declaration = /^\s*([a-zA-Z-]+)\s*:/.exec(line)
    if (declaration !== null && !line.trim().endsWith('{')) {
      if (declaration[1].startsWith('--')) customs.add(declaration[1])
      else properties.add(declaration[1])
    } else if (line.trim().endsWith('{') && !/^[@.&]/.test(line.trim())) {
      // A rule whose selector does not start with the class (`:where(.space-x-4 > :not(:last-child))`,
      // `:is(.\*\:p-4 > *)`): its subject is another element.
      selectsOthers = true
    }
  }
  return { properties: [...properties], customs: [...customs], selectsOthers }
}

function categoryOf(property: string): string {
  return CATEGORIES.find(([pattern]) => pattern.test(property))![1]
}

export interface Census {
  version: string
  entries: Entry[]
  /** Tailwind's whole CSS (theme variables, `@property`, layers) for these classes, by a compiler of its own. */
  build(classes: string[]): Promise<string>
}

/** Values tried in `root-[…]`; Tailwind decides which a utility accepts. One per type is kept for a root. */
const ARBITRARY: [type: string, value: string][] = [
  ['length', '13px'],
  ['percentage', '37%'],
  ['color', '#12a45f'],
  ['integer', '3'],
  ['number', '0.35'],
  ['angle', '45deg'],
  ['time', '150ms'],
  ['ratio', '4/3'],
  ['calc', 'calc(100%-13px)'],
]

export async function census(): Promise<Census> {
  const node = require('@tailwindcss/node') as TailwindNode
  const version = (JSON.parse(readFileSync(require.resolve('tailwindcss/package.json'), 'utf8')) as { version: string }).version
  const design = await node.__unstable__loadDesignSystem(INPUT, { base: PACKAGE })
  const entries: Entry[] = []
  const seen = new Set<string>()
  const add = (cls: string, kind: Entry['kind'], css: string | null, family?: string, category?: string): boolean => {
    if (css === null || seen.has(cls)) return false
    seen.add(cls)
    const found = facts(css)
    const parsed = [...design.parseCandidate(cls)][0]
    const custom = found.properties.length === 0 ? CUSTOM_FAMILIES.find(([pattern]) => found.customs.some((name) => pattern.test(name))) : undefined
    const property = found.properties[0] ?? custom?.[1] ?? found.customs[0] ?? 'nothing'
    const ownFamily = parsed?.kind === 'functional' && parsed.root !== undefined ? parsed.root.replace(/^-/, '') : `(${property})`
    entries.push({ cls, kind, family: family ?? ownFamily, category: category ?? custom?.[2] ?? categoryOf(property), css, ...found })
    return true
  }

  const list = design.getClassList()
  const names = list.map(([name]) => name)
  const sheets = design.candidatesToCss(names)
  names.forEach((name, i) => add(name, 'utility', sheets[i]))

  // An arbitrary value of each type a functional utility accepts, and an opacity modifier where it takes one.
  const roots = new Map<string, { sample: string; modifiers: boolean }>()
  const cssOf = new Map(names.map((name, i) => [name, sheets[i] ?? '']))
  for (const [name, { modifiers }] of list) {
    // A platform role is no sample of a modifier: Chrome has no such color.
    if (/var\(--(label|accent|on-accent|link|separator|placeholder|fill|background|system-|font-|[a-z-]+-(label|background|fill))/.test(cssOf.get(name) ?? '')) continue
    const parsed = [...design.parseCandidate(name)][0]
    if (parsed?.kind !== 'functional' || parsed.root === undefined) continue
    const root = roots.get(parsed.root)
    if (root === undefined) roots.set(parsed.root, { sample: name, modifiers: modifiers.length > 0 })
    else if (modifiers.length > 0 && !root.modifiers) roots.set(parsed.root, { sample: name, modifiers: true })
  }
  const probes: string[] = []
  for (const [root, { sample, modifiers }] of roots) {
    for (const [, value] of ARBITRARY) probes.push(`${root}-[${value}]`)
    if (modifiers) probes.push(`${sample}/50`, `${sample}/[0.33]`)
  }
  const probeSheets = design.candidatesToCss(probes)
  const kept = new Set<string>()
  probes.forEach((probe, i) => {
    const css = probeSheets[i]
    if (css === null) return
    // One probe per root and CSS shape: `w-[13px]` and `w-[37%]` are both kept, a second length is not made.
    const shape = `${probe.replace(/\[.*$/, '')}|${css.replace(/\.[^{]*\{/, '{')}`
    if (kept.has(shape)) return
    kept.add(shape)
    add(probe, 'arbitrary', css)
  })

  // Every variant over one utility whose effect a painter is told of.
  const PROBE = 'bg-red-500'
  const variantNames: [string, string][] = []
  const arbitraryValues: Record<string, string> = {
    data: '[state=open]', aria: '[sort=ascending]', supports: '[display:grid]', min: '[500px]', max: '[500px]', has: '[.fx-kid]', not: '[.fx-kid]',
    in: '[.group]', group: '[.fx-box]', peer: '[.fx-kid]', nth: '[2n+1]', 'nth-last': '[2n+1]', 'nth-of-type': '[2n+1]', 'nth-last-of-type': '[2n+1]',
    '@': '[200px]', '@min': '[200px]', '@max': '[200px]',
  }
  for (const variant of design.getVariants()) {
    const forms: string[] = []
    if (variant.values.length > 0) for (const value of variant.values) forms.push(variant.hasDash ? `${variant.name}-${value}` : `${variant.name}${value}`)
    else if (!variant.isArbitrary) forms.push(variant.name)
    const arbitrary = arbitraryValues[variant.name]
    if (variant.isArbitrary && arbitrary !== undefined) forms.push(variant.name === '@' ? `@${arbitrary}` : `${variant.name}-${arbitrary}`)
    if (forms.length === 0) forms.push(variant.name)
    for (const form of forms) variantNames.push([variant.name, form])
  }
  const variantSheets = design.candidatesToCss(variantNames.map(([, form]) => `${form}:${PROBE}`))
  variantNames.forEach(([name, form], i) => add(`${form}:${PROBE}`, 'variant', variantSheets[i], name, 'Variants'))

  return {
    version,
    entries,
    async build(classes) {
      const compiler = await node.compile(INPUT, { base: PACKAGE, onDependency() {} })
      return compiler.build(classes)
    },
  }
}

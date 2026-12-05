// The element trees a class is tried in. A fixture is chosen by the properties the class's CSS declares, by one
// table for every utility: a class is never given a tree of its own. A class the table has no better place for is
// tried on a plain box.
import { el, type CNode } from '../types'
import type { Entry } from './census'

export type Kind = 'box' | 'auto-height' | 'text' | 'children' | 'flex-container' | 'flex-item' | 'grid-container' | 'grid-item' | 'positioned' | 'variant'

/**
 * The fixtures' own styles, in the first cascade layer: every rule of Tailwind's sheet (all layered later) wins
 * over them, so a utility changes what the fixture gave. The stage is each tree's root.
 */
export const FIXTURE_CSS = `@layer nuc-fixture {
  /* The text styles are declared, so that a text has them in both worlds: undeclared, a browser's are its own
     defaults (16px, black) and a native text's are its platform's, which is no difference of CSS. */
  .fx-stage { position: relative; width: 300px; height: 200px; color: rgb(10, 20, 30); font-size: 16px; font-weight: 400; }
  .fx-box { width: 120px; height: 80px; }
  .fx-autoh { width: 120px; }
  .fx-kid { width: 40px; height: 30px; }
  .fx-fill { width: 100%; height: 100%; }
  .fx-row { display: flex; width: 240px; }
  .fx-flexc { display: flex; flex-wrap: wrap; width: 130px; height: 160px; }
  .fx-flex { display: flex; width: 240px; height: 100px; }
  .fx-gridc { display: grid; grid-template-columns: 60px 60px 60px; width: 240px; height: 160px; }
  .fx-grid { display: grid; grid-template-columns: repeat(4, 50px); grid-template-rows: repeat(3, 40px); width: 240px; height: 160px; }
  .fx-cell { min-width: 10px; min-height: 10px; }
  .fx-abs { position: absolute; width: 60px; height: 40px; }
  .fx-vbox { width: 240px; }
}
`

const TEXT = /^(color|font|line-height|letter-spacing|text-|white-space|word-break|overflow-wrap|hyphens|-webkit-hyphens|-webkit-line-clamp|line-clamp|tab-size|vertical-align|-webkit-font-smoothing|-moz-osx-font-smoothing|list-style|content$)/
const BY_PROPERTY: [RegExp, Kind[]][] = [
  [/^(gap|row-gap|column-gap|justify-content|align-items|align-content)$/, ['flex-container', 'grid-container']],
  [/^(flex-direction|flex-wrap|flex-flow)$/, ['flex-container']],
  [/^(grid-template|grid-auto|justify-items|place-items|place-content)/, ['grid-container']],
  [/^(order|align-self)$/, ['flex-item', 'grid-item']],
  [/^(flex|flex-grow|flex-shrink|flex-basis)$/, ['flex-item']],
  [/^(grid-column|grid-row|grid-area|justify-self|place-self)/, ['grid-item']],
  [/^(top|right|bottom|left|inset|z-index)/, ['positioned']],
  // A margin shows against what is around the box: below it in a block, beside it in a row.
  [/^margin/, ['box', 'flex-item']],
  // A ratio decides a side that nothing else fixes.
  [/^aspect-ratio$/, ['auto-height']],
  [TEXT, ['text']],
]

/**
 * Utilities that only set a custom property say nothing alone: Tailwind composes them with the utility that reads
 * it (`ring-red-500` with `ring-2`). By the property set: the classes that read it, and where they are tried.
 */
const COMPANIONS: [RegExp, string, Kind][] = [
  [/^--tw-ring-offset/, 'ring-2 ring-offset-2', 'box'],
  [/^--tw-ring-color/, 'ring-2', 'box'],
  [/^--tw-inset-ring-color/, 'inset-ring-2', 'box'],
  [/^--tw-shadow-color/, 'shadow-lg', 'box'],
  [/^--tw-inset-shadow-color/, 'inset-shadow-sm', 'box'],
  [/^--tw-drop-shadow/, 'drop-shadow-lg', 'box'],
  [/^--tw-text-shadow-color/, 'text-shadow-lg', 'text'],
  [/^--tw-gradient-/, 'bg-linear-to-r', 'box'],
  [/^--tw-space-x-reverse/, 'space-x-4', 'children'],
  [/^--tw-space-y-reverse/, 'space-y-4', 'children'],
  [/^--tw-divide-x-reverse/, 'divide-x-2', 'children'],
  [/^--tw-divide-y-reverse/, 'divide-y-2', 'children'],
]

/**
 * Properties that paint only together with another one: the classes that declare that other one. For a class all
 * of whose properties are of the set (`border-red-500` declares only a border colour).
 */
const PAINTS_WITH: [RegExp, string, Kind][] = [
  [/^border(-(top|right|bottom|left|inline|block)(-(start|end))?)?-color$/, 'border-4', 'box'],
  [/^outline-(color|offset)$/, 'outline-2', 'box'],
  [/^(text-decoration-(color|style|thickness)|text-underline-offset)$/, 'underline', 'text'],
  [/^(transform-origin)$/, 'rotate-45', 'box'],
]

export interface Placement {
  kind: Kind
  /** Classes tried together with the class under test. */
  companions: string[]
}

export function placements(entry: Entry): Placement[] {
  if (entry.kind === 'variant') return [{ kind: 'variant', companions: [] }]
  if (entry.properties.length === 0) {
    const companion = COMPANIONS.find(([pattern]) => entry.customs.some((name) => pattern.test(name)))
    if (companion !== undefined) return [{ kind: companion[2], companions: companion[1].split(' ') }]
  }
  const paintsWith = PAINTS_WITH.find(([pattern]) => entry.properties.length > 0 && entry.properties.every((property) => pattern.test(property)))
  if (entry.selectsOthers) return [{ kind: 'children', companions: paintsWith === undefined ? [] : ['divide-y-2'] }]
  if (paintsWith !== undefined) return [{ kind: paintsWith[2], companions: [paintsWith[1]] }]
  const kinds = new Set<Kind>()
  for (const property of entry.properties) for (const kind of BY_PROPERTY.find(([pattern]) => pattern.test(property))?.[1] ?? []) kinds.add(kind)
  if (kinds.size === 0) kinds.add('box')
  return [...kinds].map((kind) => ({ kind, companions: [] }))
}

const kid = (): CNode => el('fx-kid')
const kids = (n: number): CNode[] => Array.from({ length: n }, kid)

/** What Tailwind's attribute variants read (`aria-*` names with `="true"`, the arbitrary forms census.ts probes). */
const VARIANT_ATTRIBUTES: Record<string, string> = {
  'data-state': 'open',
  'aria-sort': 'ascending',
  ...Object.fromEntries(
    ['busy', 'checked', 'disabled', 'expanded', 'hidden', 'pressed', 'readonly', 'required', 'selected'].map((n) => [`aria-${n}`, 'true']),
  ),
}

/** The tree of a fixture with `cls` on its subject; `cls` empty gives the bare fixture, what the class is compared with. */
export function tree(kind: Kind, cls: string, forced: boolean): CNode {
  const on = (base: string): string => (cls === '' ? base : `${base} ${cls}`)
  switch (kind) {
    case 'box':
      // A fixed child and one that fills what the box leaves it (padding shows in it), then a sibling.
      return el('fx-stage', el(on('fx-box'), kid(), el('fx-fill')), kid())
    case 'auto-height':
      return el('fx-stage', el(on('fx-autoh'), kid()), kid())
    case 'text':
      return el('fx-stage', { cls: on('fx-text'), styledText: true })
    case 'children':
      return el('fx-stage', el(on('fx-row'), ...kids(3)))
    case 'flex-container':
      return el('fx-stage', el(on('fx-flexc'), ...kids(5)))
    case 'flex-item':
      return el('fx-stage', el('fx-flex', kid(), el(on('fx-kid')), kid()))
    case 'grid-container':
      return el('fx-stage', el(on('fx-gridc'), ...kids(5)))
    case 'grid-item':
      return el('fx-stage', el('fx-grid', kid(), el(on('fx-cell')), kid(), kid()))
    case 'positioned':
      return el('fx-stage', el(on('fx-abs'), kid()))
    case 'variant': {
      // The class on elements in every position a structural variant tells apart (first, middle with a child, last,
      // an only child that is empty), inside a `group` and after a `peer`. `forced`: the group, the peer and the
      // middle element are hovered, pressed and focused, and have the attributes the attribute variants read
      // (`data-[state=open]:`, `aria-checked:` … `aria-[sort=ascending]:`; the middle one also `inert`).
      const states = forced ? (['hover', 'active', 'focus'] as const).slice() : undefined
      const attrs = forced ? VARIANT_ATTRIBUTES : undefined
      return el(
        'fx-stage',
        {
          cls: 'group fx-vbox',
          states,
          attrs,
          children: [
            { cls: 'peer fx-kid', states, attrs },
            el(on('fx-kid')),
            { cls: on('fx-kid'), states, attrs, inert: forced ? true : undefined, children: [el(on('fx-kid'))] },
            el(on('fx-kid')),
          ],
        },
      )
    }
  }
}

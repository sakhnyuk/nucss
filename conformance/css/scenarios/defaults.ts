// nucss's components without a `className`: CSS boxes like any other, with the
// `layout` prop as their inline style. Chrome gets `<div style="…">` with the same values (types.ts `inlineStyle`).
// Then the 41 React Native idioms of the M1 harness (../../scenarios/x3-idioms.ts), written with our components:
// what an RN developer's `layout` props give in CSS, against Chrome. The M1 harness keeps the same idioms for
// NitroUI's own components, against Yoga.
import type { LayoutStyleProps } from '../../lib/types'
import { idioms } from '../../scenarios/x3-idioms'
import type { Draft } from '../../scenarios/helpers'
import type { CNode, CssScenario, LayoutProp } from '../types'

/** One of our `View`s without a class. */
const v = (layout: LayoutProp | undefined, ...children: CNode[]): CNode => ({ cls: '', layout, children })
/** A text leaf of `words` words without a class. */
const t = (words: number, layout?: LayoutProp): CNode => ({ cls: '', layout, words })

export const defaults: CssScenario[] = [
  {
    name: 'defaults/block-children-stack',
    css: '',
    notes: 'A View without a class is a block: its children stack and fill its width; no flex column.',
    root: v(undefined, v({ height: 20 }), v({ height: 30, width: 100 }), t(3)),
  },
  {
    name: 'defaults/flex-props-without-display-do-nothing',
    css: '',
    notes: 'flexDirection, alignItems, gap of a block do nothing (CSS); `layout.display` makes it a flex container.',
    root: v(
      undefined,
      v({ flexDirection: 'row', alignItems: 'center', columnGap: 10 }, v({ width: 40, height: 20 }), v({ width: 40, height: 30 })),
      v({ display: 'flex', alignItems: 'center', columnGap: 10 }, v({ width: 40, height: 20 }), v({ width: 40, height: 30 })),
    ),
  },
  {
    name: 'defaults/flex-display-css-initials',
    css: '',
    notes: "In `display: flex`: `row`, `flex-shrink: 1`, `min-width: auto`, `align-items: normal` (stretch).",
    root: v(
      { display: 'flex', width: 200 },
      v({ width: 150, height: 20 }),
      v({ width: 150 }, t(2)),
    ),
  },
  {
    name: 'defaults/content-box',
    css: '',
    notes: 'CSS\'s initial `box-sizing: content-box`: padding and border are outside the width (base.css sets border-box).',
    root: v(undefined, v({ width: 100, height: 40, padding: 10, borderWidth: 2 }, v({ height: 10 }))),
  },
  {
    name: 'defaults/position-static-insets',
    css: '',
    notes: 'Insets do nothing on a static box; an absolute box is placed in its nearest positioned ancestor.',
    root: v(
      { height: 200 },
      v({ height: 50, left: 30, top: 30 }),
      v({ height: 50, padding: 10 }, v({ position: 'absolute', width: 20, height: 20, left: 5, top: 5 })),
      v({ height: 50, position: 'relative', padding: 10 }, v({ position: 'absolute', width: 20, height: 20, left: 5, top: 5 })),
    ),
  },
  {
    name: 'defaults/margins-collapse',
    css: '',
    notes: 'Adjacent vertical margins of blocks collapse.',
    root: v(undefined, v({ height: 20, marginBottom: 30 }), v({ height: 20, marginTop: 20 })),
  },
  {
    name: 'defaults/class-and-layout',
    css: '.row { display: flex; column-gap: 8px } .wide { width: 300px }',
    notes: 'A class and the layout prop on one node: the prop beats the class field by field.',
    root: v(undefined, { cls: 'row wide', layout: { width: 200, columnGap: 20 }, children: [v({ width: 40, height: 10 }), v({ width: 40, height: 10 })] }),
  },
  {
    name: 'defaults/grid-display',
    css: '.cols { grid-template-columns: 1fr 1fr }',
    root: v(undefined, { cls: 'cols', layout: { display: 'grid', rowGap: 5, columnGap: 10 }, children: [v({ height: 10 }), v({ height: 20 }), v({ height: 10 })] }),
  },
]

/** An M1 idiom's tree (NitroUI's `layout` props) as our components. */
function node(d: Draft): CNode {
  const layout = d.layout as LayoutStyleProps | undefined
  if (d.text !== undefined) return { cls: '', layout, words: d.text.words }
  return { cls: '', layout, children: (d.children ?? []).map(node) }
}

export const idiomsAsOurs: CssScenario[] = idioms.map(([name, tree], i) => ({
  name: `defaults/x3-${String(i + 1).padStart(2, '0')} ${name}`,
  css: '',
  // Chrome's viewport is at least 500 wide; the idiom's own root node keeps its 390 x 844.
  viewport: { width: 500, height: 844 },
  root: { cls: '', children: [node(tree)] },
  text: { wordWidth: 30, lineHeight: 18 },
  notes: 'An RN idiom written with our components: CSS defaults, the layout prop inline. Expected: Chrome.',
}))

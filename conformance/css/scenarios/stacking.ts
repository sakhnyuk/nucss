// Stacking: which box a press lands on where boxes overlap (`hits`, Chrome's `elementFromPoint`). nucss
// orders each parent's children by CSS's stacking order of one level (negative z-index, in flow, positioned or
// z-index 0, positive z-index; `order` for items) — crates/nucss-engine/src/stacking.rs. Points marked
// `departs` show where that differs from CSS on purpose (docs/STACKING.md).
import { el, text, type CssScenario } from '../types'

const box = 'width: 100px; height: 100px'

export const stacking: CssScenario[] = [
  {
    name: 'stacking/positioned-over-later-static',
    css: `.root { position: relative } .a { position: absolute; top: 0; left: 0; ${box} } .s { width: 200px; height: 200px }`,
    root: el('root', el('a'), el('s')),
    hits: [{ at: [50, 50] }, { at: [150, 150] }, { at: [300, 250] }],
    notes: 'CSS 2 Appendix E: a positioned box (z-index auto) paints and takes presses above in-flow blocks.',
  },
  {
    name: 'stacking/z-index-values',
    css: `.b { position: relative; ${box} } .b + .b { margin-top: -50px } .z2 { z-index: 2 } .z1 { z-index: 1 }`,
    root: el('root', el('b z2'), el('b z1'), el('b')),
    hits: [{ at: [50, 25] }, { at: [50, 75] }, { at: [50, 125] }, { at: [50, 175] }],
  },
  {
    name: 'stacking/equal-z-index-tree-order',
    css: `.b { position: relative; z-index: 3; ${box} } .b + .b { margin-top: -50px }`,
    root: el('root', el('b'), el('b')),
    hits: [{ at: [50, 75] }],
  },
  {
    name: 'stacking/negative-z-index-in-a-stacking-context',
    css: `.p { position: relative; z-index: 0; width: 200px; height: 200px }
          .n { position: absolute; inset: 0; z-index: -1 } .s { ${box} }`,
    root: el('root', el('p', el('n'), el('s'))),
    hits: [{ at: [50, 50] }, { at: [150, 150] }],
    notes: 'Inside a stacking context a negative z-index paints above its background, below its in-flow content.',
  },
  {
    name: 'stacking/z-index-on-a-static-block-does-nothing',
    css: `.z { z-index: 5; ${box} } .s { margin-top: -50px; ${box} }`,
    root: el('root', el('z'), el('s')),
    hits: [{ at: [50, 75] }],
  },
  {
    name: 'stacking/z-index-on-flex-items',
    css: `.root { display: flex; flex-direction: column; align-items: flex-start } .z { z-index: 5; ${box} }
          .s { margin-top: -50px; ${box} }`,
    root: el('root', el('z'), el('s')),
    hits: [{ at: [50, 75] }, { at: [50, 125] }],
  },
  {
    name: 'stacking/order-orders-painting',
    css: `.root { display: flex; align-items: flex-start } .i { ${box} } .late { order: 2; margin-left: -50px } .early { order: 1 }`,
    root: el('root', el('i late'), el('i early')),
    hits: [{ at: [25, 50] }, { at: [75, 50] }, { at: [125, 50] }],
    notes: 'CSS Flexbox §5.4: order-modified document order is the painting order too.',
  },
  {
    name: 'stacking/negative-z-index-on-a-flex-item',
    css: `.root { display: flex; align-items: flex-start; position: relative; z-index: 0 } .i { ${box} }
          .back { z-index: -1; margin-right: -50px }`,
    notes: 'The root is a stacking context, so the negative item stays above its box in Chrome too.',
    root: el('root', el('i back'), el('i')),
    hits: [{ at: [25, 50] }, { at: [75, 50] }],
  },
  // `visibility`: a hidden box keeps its place and takes no press; a visible child of it does.
  {
    name: 'visibility/hidden-keeps-its-box',
    css: `.h { visibility: hidden; ${box} } .s { ${box} }`,
    root: el('root', el('h'), el('s')),
    hits: [{ at: [50, 50] }, { at: [50, 150] }],
  },
  {
    name: 'visibility/a-visible-child-of-a-hidden-box',
    css: `.h { visibility: hidden; width: 200px; height: 200px } .v { visibility: visible; ${box} } .i { ${box} }`,
    root: el('root', el('h', el('v'), el('i'))),
    hits: [{ at: [50, 50] }, { at: [50, 150] }, { at: [150, 150] }],
  },
  {
    name: 'visibility/collapse-is-hidden-outside-tables',
    css: `.c { visibility: collapse; ${box} } .s { ${box} }`,
    root: el('root', el('c'), el('s')),
    hits: [{ at: [50, 50] }, { at: [50, 150] }],
  },
  {
    name: 'visibility/a-hidden-box-over-a-visible-one',
    css: `.root { position: relative } .under { ${box} } .over { position: absolute; top: 0; left: 0; visibility: hidden; ${box} }`,
    root: el('root', el('under'), el('over')),
    hits: [{ at: [50, 50] }],
    notes: 'A press goes through a hidden box to what is under it.',
  },
  // `pointer-events`: a `none` box lets a press through to what is under it; a child with `auto` still takes it.
  {
    name: 'pointer-events/none-lets-a-press-through',
    css: `.root { position: relative } .under { width: 200px; height: 200px }
          .over { position: absolute; top: 0; left: 0; width: 200px; height: 200px; pointer-events: none }
          .auto { pointer-events: auto; width: 50px; height: 50px } .x { width: 50px; height: 50px }`,
    root: el('root', el('under'), el('over', el('auto'), el('x'))),
    hits: [{ at: [25, 25] }, { at: [25, 75] }, { at: [150, 150] }, { at: [300, 250] }],
    notes: 'The `auto` child takes its press; the inheriting `.x` and the box itself let theirs through to `.under`.',
  },
  {
    name: 'pointer-events/auto-under-none-under-none',
    css: `.none { pointer-events: none; width: 200px; height: 200px } .auto { pointer-events: auto; width: 50px; height: 50px }`,
    root: el('root', el('none', el('none', el('auto')))),
    hits: [{ at: [25, 25] }, { at: [150, 150] }],
  },
  // `white-space: nowrap` on a text: one line; its min-content is the line (Tailwind's `truncate` adds `overflow: hidden`,
  // which takes an item's automatic minimum to 0).
  {
    name: 'truncate/nowrap-in-a-narrow-block',
    css: `.box { width: 100px } .t { white-space: nowrap }`,
    root: el('root', el('box', text('t', 10))),
  },
  {
    name: 'truncate/nowrap-flex-item-keeps-its-line',
    css: `.row { display: flex; width: 200px; align-items: flex-start } .t { white-space: nowrap }`,
    root: el('root', el('row', text('t', 10))),
  },
  {
    name: 'truncate/truncate-flex-item-shrinks',
    css: `.row { display: flex; width: 200px; align-items: flex-start } .t { white-space: nowrap; overflow: hidden; text-overflow: ellipsis }`,
    root: el('root', el('row', text('t', 10))),
  },
  {
    name: 'truncate/nowrap-absolute-is-the-line',
    css: `.root { position: relative } .t { position: absolute; top: 0; left: 0; white-space: nowrap }`,
    root: el('root', text('t', 20)),
  },
  {
    name: 'truncate/nowrap-inherited',
    css: `.box { width: 100px; white-space: nowrap } .t { }`,
    root: el('root', el('box', text('t', 10))),
  },
  // Where every parent being a stacking context differs from CSS.
  {
    name: 'stacking/departure-no-escape-from-the-parent',
    css: `.wrap { ${box} } .up { position: relative; z-index: 10; ${box} } .over { position: relative; margin-top: -50px; ${box} }`,
    root: el('root', el('wrap', el('up')), el('over')),
    hits: [{ at: [50, 25] }, { at: [50, 75], departs: "a z-index doesn't lift a box above its parent's later siblings" }],
  },
  {
    name: 'stacking/departure-negative-z-index-above-the-parents-box',
    css: `.root { position: relative } .p { width: 200px; height: 200px } .n { position: absolute; inset: 0; z-index: -1 }`,
    root: el('root', el('p', el('n'))),
    hits: [{ at: [50, 50], departs: "a negative z-index stays above its parent's own box when the parent is no stacking context" }],
  },
  {
    name: 'stacking/departure-outside-the-parents-box',
    css: `.p { position: relative; ${box} } .o { position: absolute; left: 50px; top: 0; ${box} }`,
    root: el('root', el('p', el('o'))),
    hits: [{ at: [75, 50] }, { at: [125, 50], departs: "the part of a box outside its parent's box takes no press" }],
  },
]

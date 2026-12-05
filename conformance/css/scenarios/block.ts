// Block flow: stacking, margins and their collapsing, auto margins, percentages, box-sizing, min/max sizes, text.
import { el, text, type CssScenario } from '../types'

export const block: CssScenario[] = [
  {
    name: 'block/stack',
    css: `.a { height: 50px } .b { height: 30px; width: 120px } .c { height: 20px }`,
    root: el('root', el('a'), el('b'), el('c')),
  },
  {
    name: 'block/margin-collapse-siblings',
    css: `.a { height: 20px; margin-bottom: 30px } .b { height: 20px; margin-top: 20px; margin-bottom: 5px }
          .c { height: 20px; margin-top: 15px }`,
    root: el('root', el('a'), el('b'), el('c')),
  },
  {
    name: 'block/margin-collapse-negative',
    css: `.a { height: 20px; margin-bottom: 30px } .b { height: 20px; margin-top: -10px }
          .c { height: 20px; margin-top: -25px } .d { height: 20px }`,
    root: el('root', el('a'), el('b'), el('c'), el('d')),
  },
  {
    name: 'block/margin-collapse-parent-first-child',
    css: `.first { height: 10px } .outer { margin-top: 10px } .inner { margin-top: 25px; height: 20px }`,
    root: el('root', el('first'), el('outer', el('inner'))),
  },
  {
    name: 'block/margin-collapse-blocked-by-padding',
    css: `.first { height: 10px } .outer { margin-top: 10px; padding-top: 1px } .inner { margin-top: 25px; height: 20px }`,
    root: el('root', el('first'), el('outer', el('inner'))),
  },
  {
    name: 'block/margin-collapse-blocked-by-border',
    css: `.first { height: 10px } .outer { margin-top: 10px; border-top: 2px solid } .inner { margin-top: 25px; height: 20px }`,
    root: el('root', el('first'), el('outer', el('inner'))),
  },
  {
    name: 'block/margin-collapse-parent-last-child',
    css: `.outer { margin-bottom: 5px } .inner { height: 20px; margin-bottom: 30px } .after { height: 10px }`,
    root: el('root', el('outer', el('inner')), el('after')),
  },
  {
    name: 'block/margin-collapse-through-empty',
    css: `.a { height: 10px; margin-bottom: 10px } .empty { margin-top: 20px; margin-bottom: 15px }
          .b { height: 10px; margin-top: 5px }`,
    root: el('root', el('a'), el('empty'), el('b')),
  },
  {
    name: 'block/margin-collapse-nested-chain',
    css: `.first { height: 10px } .l1 { margin-top: 10px } .l2 { margin-top: 30px } .l3 { margin-top: 20px; height: 10px }`,
    root: el('root', el('first'), el('l1', el('l2', el('l3')))),
  },
  {
    name: 'block/auto-margins',
    css: `.a { width: 200px; margin: 0 auto; height: 10px } .b { width: 100px; margin-left: auto; height: 10px }
          .c { width: 100px; margin-right: auto; margin-left: 30px; height: 10px }`,
    root: el('root', el('a'), el('b'), el('c')),
  },
  {
    name: 'block/percent-width',
    css: `.box { width: 300px } .a { width: 50%; height: 10px } .b { width: 25%; padding-left: 10%; height: 10px }
          .c { margin-left: 20%; height: 10px }`,
    root: el('root', el('box', el('a'), el('b'), el('c'))),
  },
  {
    name: 'block/percent-padding-margin-of-width',
    css: `.box { width: 200px; height: 100px } .a { padding: 10% 5%; height: 0 } .b { margin: 10% 0; height: 10px }`,
    root: el('root', el('box', el('a'), el('b'))),
  },
  {
    name: 'block/box-sizing',
    css: `.a { width: 100px; padding: 10px; border: 5px solid; height: 50px }
          .b { width: 100px; padding: 10px; border: 5px solid; height: 50px; box-sizing: border-box }
          .c { width: 10px; padding: 10px; box-sizing: border-box; height: 10px }`,
    root: el('root', el('a'), el('b'), el('c')),
  },
  {
    name: 'block/min-max-width',
    css: `.a { width: 50%; max-width: 150px; height: 10px } .b { width: 10px; min-width: 30%; height: 10px }
          .c { max-width: 100px; min-width: 200px; height: 10px } .d { max-width: 60px; height: 10px }`,
    root: el('root', el('a'), el('b'), el('c'), el('d')),
  },
  {
    name: 'block/min-max-height',
    css: `.a { min-height: 40px } .b { height: 100px; max-height: 60px } .c { height: 20% }
          .d { height: 10px; min-height: 15% }`,
    root: el('root', el('a'), el('b'), el('c'), el('d')),
  },
  {
    name: 'block/percent-height-in-auto-parent',
    css: `.box { width: 100px } .a { height: 50%; } .b { height: 30px }`,
    root: el('root', el('box', el('a'), el('b'))),
    notes: 'A percentage height of an auto-height parent behaves as auto.',
  },
  {
    name: 'block/text-wrap',
    css: `.box { width: 100px } .p { padding: 5px } .q { width: 50px }`,
    root: el('root', el('box', text('t1', 10), text('p', 10), text('q', 3))),
  },
  {
    name: 'block/padding-border-content-height',
    css: `.box { padding: 10px 20px; border: 3px solid } .a { height: 30px }`,
    root: el('root', el('box', el('a'))),
  },
  {
    name: 'order/block-ignores',
    css: `.i { height: 10px } .a { order: 2; width: 30px } .b { order: -1; width: 60px }`,
    root: el('root', el('i a'), el('i b'), el('i')),
    notes: 'order applies to flex and grid items only (CSS Display 3 §5.1): a block keeps document order.',
  },
  {
    name: 'block/flow-root-margins',
    css: `.k { height: 10px; margin: 15px 0 } .b { margin-top: 5px } .f { display: flow-root; margin-top: 5px }`,
    root: el('root', el('b', el('k')), el('f', el('k')), el('b', el('k'))),
    notes: 'A block lets its first child\'s margin collapse through its top; a flow-root keeps its children\'s margins inside.',
  },
  {
    name: 'block/flow-root-empty',
    css: `.a { height: 10px; margin-bottom: 20px } .e { margin: 10px 0 } .f { display: flow-root; margin: 10px 0 } .z { height: 10px; margin-top: 5px }`,
    root: el('root', el('a'), el('e'), el('z'), el('a'), el('f'), el('z')),
    notes: 'An empty block\'s margins collapse through it with its neighbours\' (.z at 30); an empty flow-root\'s don\'t: it establishes a block formatting context (.z at 80).',
  },
  // Inline-level boxes (`inline-block`, `inline-flex`, `inline-grid`). nucss has no line boxes, and the
  // scenarios stay clear of what only a line box gives: each has at most one inline-level box in a line (two in a
  // block container stand one under the other here, side by side in a browser), and the block container's font
  // size is 0, so that its line has no height of its own (in a browser the line's strut adds the font's descent
  // under an inline-block: 4px with a 16px font).
  {
    name: 'inline/block-shrinks-to-fit',
    css: `.root { font-size: 0 } .b { display: inline-block; padding: 5px; border: 2px solid } .k { width: 70px; height: 20px; margin: 10px 0 } .after { height: 10px }`,
    root: el('root', el('b', el('k')), el('after')),
    notes: 'An inline-block is as wide as its content and keeps its child\'s margins inside (its own formatting context).',
  },
  {
    name: 'inline/flex-in-block',
    css: `.root { font-size: 0 } .f { display: inline-flex; gap: 6px; padding: 4px } .k { width: 30px; height: 20px } .after { height: 10px }`,
    root: el('root', el('f', el('k'), el('k'), el('k')), el('after')),
    notes: 'An inline-flex container is a flex container that is as wide as its items.',
  },
  {
    name: 'inline/grid-in-block',
    css: `.root { font-size: 0 } .g { display: inline-grid; grid-template-columns: 40px 60px; gap: 5px } .k { height: 20px } .after { height: 10px }`,
    root: el('root', el('g', el('k'), el('k'), el('k')), el('after')),
  },
  {
    name: 'inline/sized',
    css: `.root { font-size: 0 } .b { display: inline-block; width: 50%; height: 40px; margin: 5px 10px } .f { display: inline-flex; width: 120px; height: 30px } .after { height: 10px }`,
    root: el('root', el('b'), el('after'), el('f', el('after')), el('after')),
    notes: 'A width wins over shrink-to-fit; an inline-block\'s vertical margins are its own.',
  },
  {
    name: 'inline/blockified-flex-item',
    css: `.row { display: flex; height: 60px } .col { display: flex; flex-direction: column; width: 200px }
          .i { display: inline-flex; padding: 3px } .b { display: inline-block; flex: 1 } .k { width: 30px; height: 20px }`,
    root: el('root', el('row', el('i', el('k')), el('b', el('k'))), el('col', el('i', el('k')), el('b', el('k')))),
    notes: 'A flex item is blockified (CSS Display 3 §2.7): it stretches and flexes as any item.',
  },
  {
    name: 'inline/blockified-grid-item-and-out-of-flow',
    css: `.g { display: grid; grid-template-columns: 80px 120px; position: relative; height: 100px } .i { display: inline-grid }
          .abs { display: inline-flex; position: absolute; left: 10px; right: 20px; top: 50px; height: 20px } .k { width: 30px; height: 20px }`,
    root: el('root', el('g', el('i', el('k')), el('i', el('k')), el('abs', el('k')))),
    notes: 'A grid item stretches in its cell; an absolutely positioned inline-flex stretches between its insets, as a block does.',
  },
  {
    name: 'inline/max-content-parent',
    css: `.fit { width: max-content; padding: 4px; font-size: 0 } .b { display: inline-block } .k { width: 90px; height: 20px }`,
    root: el('root', el('fit', el('b', el('k')))),
  },
]

// Flexbox: direction, wrap, grow / shrink / basis and the flex shorthand, alignment, justification, gap, order,
// nesting, auto margins, items with text.
import { el, many, text, type CssScenario } from '../types'

const row = `.row { display: flex; width: 300px; height: 50px }`

export const flex: CssScenario[] = [
  {
    name: 'flex/row-stretch',
    css: `.root { display: flex } .a { width: 50px; height: 20px } .b { width: 60px } .c { padding: 10px }`,
    root: el('root', el('a'), el('b'), el('c')),
  },
  {
    name: 'flex/column',
    css: `.col { display: flex; flex-direction: column; height: 200px; width: 150px }
          .a { height: 30px } .b { height: 40px; width: 50px } .c { flex-grow: 1 }`,
    root: el('root', el('col', el('a'), el('b'), el('c'))),
  },
  {
    name: 'flex/row-reverse',
    css: `${row} .row { flex-direction: row-reverse } .a { width: 50px } .b { width: 70px; margin-left: 10px }`,
    root: el('root', el('row', el('a'), el('b'))),
  },
  {
    name: 'flex/column-reverse',
    css: `.col { display: flex; flex-direction: column-reverse; height: 200px } .a { height: 30px } .b { height: 50px }`,
    root: el('root', el('col', el('a'), el('b'))),
  },
  {
    name: 'flex/grow',
    css: `${row} .a { flex-grow: 1 } .b { flex-grow: 2 } .c { width: 30px }`,
    root: el('root', el('row', el('a'), el('b'), el('c'))),
  },
  {
    name: 'flex/shrink-weighted-by-basis',
    css: `${row} .a { width: 200px } .b { width: 100px; flex-shrink: 2 } .c { width: 100px; flex-shrink: 0 }`,
    root: el('root', el('row', el('a'), el('b'), el('c'))),
  },
  {
    name: 'flex/shorthand-numbers',
    css: `${row} .a { flex: 1 } .b { flex: 2 } .c { flex: 1 50px }`,
    root: el('root', el('row', el('a'), el('b'), el('c'))),
  },
  {
    name: 'flex/shorthand-keywords',
    css: `.row { display: flex; width: 400px; height: 40px }
          .a { flex: auto; width: 50px } .b { flex: none; width: 100px } .c { flex: initial; width: 100px }
          .d { flex: 0 0 60px }`,
    root: el('root', el('row', el('a'), el('b'), el('c'), el('d'))),
  },
  {
    name: 'flex/shorthand-shrink-overflow',
    css: `.row { display: flex; width: 200px; height: 40px }
          .a { flex: auto; width: 150px } .b { flex: initial; width: 150px } .c { flex: none; width: 50px }`,
    root: el('root', el('row', el('a'), el('b'), el('c'))),
  },
  {
    name: 'flex/basis',
    css: `${row} .a { flex-basis: 100px; width: 50px } .b { flex-basis: 25% } .c { flex-basis: auto; width: 40px }
          .d { flex-basis: 0; flex-grow: 1 }`,
    root: el('root', el('row', el('a'), el('b'), el('c'), el('d'))),
  },
  {
    name: 'flex/wrap',
    css: `.row { display: flex; flex-wrap: wrap; width: 250px } .i { width: 100px; height: 30px }`,
    root: el('root', el('row', ...many(5, 'i'))),
  },
  {
    name: 'flex/wrap-reverse',
    css: `.row { display: flex; flex-wrap: wrap-reverse; width: 250px; height: 100px } .i { width: 100px; height: 30px }`,
    root: el('root', el('row', ...many(3, 'i'))),
  },
  {
    name: 'flex/wrap-column',
    css: `.col { display: flex; flex-direction: column; flex-wrap: wrap; height: 100px; width: 200px }
          .i { width: 40px; height: 40px }`,
    root: el('root', el('col', ...many(5, 'i'))),
  },
  {
    name: 'flex/align-items',
    css: `.r { display: flex; height: 60px; width: 200px } .s { align-items: flex-start } .c { align-items: center }
          .e { align-items: flex-end } .i { width: 30px; height: 20px } .j { width: 30px; height: 40px }`,
    root: el(
      'root',
      el('r s', el('i'), el('j')),
      el('r c', el('i'), el('j')),
      el('r e', el('i'), el('j')),
    ),
  },
  {
    name: 'flex/align-items-baseline',
    css: `.r { display: flex; align-items: baseline; width: 300px } .a { height: 20px; width: 30px }
          .b { height: 40px; width: 30px; margin-top: 10px } .c { height: 10px; width: 60px; padding-bottom: 5px }`,
    root: el('root', el('r', el('a'), el('b'), el('c'))),
    notes: 'Boxes without text: each baseline is synthesized from the border box (its bottom edge).',
  },
  {
    name: 'flex/align-items-baseline-nested-block',
    css: `.r { display: flex; align-items: baseline; width: 300px } .a { height: 30px; width: 30px }
          .d { width: 50px } .e { height: 10px; margin-top: 5px } .f { height: 20px }`,
    root: el('root', el('r', el('a'), el('d', el('e'), el('f')))),
    notes: 'A block item whose children have no text has no first line box: Chrome synthesizes its baseline.',
  },
  {
    name: 'flex/align-self',
    css: `.r { display: flex; height: 80px; width: 300px; align-items: center } .i { width: 30px; height: 20px }
          .a { align-self: flex-start } .b { align-self: flex-end } .c { align-self: stretch; height: auto }
          .d { align-self: auto }`,
    root: el('root', el('r', el('i a'), el('i b'), el('i c'), el('i d'))),
  },
  {
    name: 'flex/align-content',
    css: `.r { display: flex; flex-wrap: wrap; width: 200px; height: 200px } .i { width: 80px; height: 30px }
          .c { align-content: center } .sb { align-content: space-between }`,
    root: el('root', el('r c', ...many(3, 'i')), el('r sb', ...many(5, 'i'))),
  },
  {
    name: 'flex/align-content-stretch',
    css: `.r { display: flex; flex-wrap: wrap; width: 200px; height: 200px } .i { width: 80px; min-height: 30px }`,
    root: el('root', el('r', ...many(3, 'i'))),
  },
  {
    name: 'flex/justify-center-end',
    css: `.r { display: flex; width: 300px; height: 20px } .c { justify-content: center } .e { justify-content: flex-end }
          .i { width: 50px }`,
    root: el('root', el('r c', el('i'), el('i')), el('r e', el('i'), el('i'))),
  },
  {
    name: 'flex/justify-space-between',
    css: `.r { display: flex; width: 300px; height: 20px; justify-content: space-between } .i { width: 50px }`,
    root: el('root', el('r', el('i'), el('i'), el('i'))),
  },
  {
    name: 'flex/justify-space-around',
    css: `.r { display: flex; width: 300px; height: 20px; justify-content: space-around } .i { width: 50px }`,
    root: el('root', el('r', el('i'), el('i'), el('i'))),
  },
  {
    name: 'flex/justify-space-evenly',
    css: `.r { display: flex; width: 310px; height: 20px; justify-content: space-evenly } .i { width: 50px }`,
    root: el('root', el('r', el('i'), el('i'), el('i'))),
  },
  {
    name: 'flex/gap',
    css: `.r { display: flex; flex-wrap: wrap; gap: 10px 20px; width: 250px } .i { width: 70px; height: 30px }`,
    root: el('root', el('r', ...many(5, 'i'))),
  },
  {
    name: 'flex/gap-percent-column',
    css: `.r { display: flex; column-gap: 10%; width: 300px; height: 30px } .i { flex: 1 }`,
    root: el('root', el('r', ...many(3, 'i'))),
  },
  {
    name: 'flex/order',
    css: `${row} .i { width: 40px } .a { order: 2 } .b { order: -1 } .c { order: 1 }`,
    root: el('root', el('row', el('i a'), el('i b'), el('i c'), el('i'))),
  },
  {
    name: 'flex/nested',
    css: `.r { display: flex; width: 300px; height: 100px } .col { display: flex; flex-direction: column; flex: 1 }
          .inner { display: flex; flex: 1 } .x { flex: 1 } .y { width: 20px } .side { width: 50px } .top { height: 30px }`,
    root: el('root', el('r', el('side'), el('col', el('top'), el('inner', el('x'), el('y'))))),
  },
  {
    name: 'flex/auto-margins',
    css: `${row} .i { width: 40px; height: 20px } .push { margin-left: auto } .center { margin: auto }`,
    root: el('root', el('row', el('i'), el('i push')), el('row', el('i center'))),
  },
  {
    name: 'flex/max-width-redistribution',
    css: `${row} .i { flex: 1 } .m { max-width: 50px } .n { min-width: 150px }`,
    root: el('root', el('row', el('i m'), el('i'), el('i n'))),
  },
  {
    name: 'flex/text-items-shrink',
    css: `.r { display: flex; width: 300px }`,
    root: el('root', el('r', text('a', 3), text('b', 10))),
    notes: 'Max-content 90 + 300 > 300: both shrink, never below min-content (one word, 30).',
  },
  {
    name: 'flex/text-item-flex-1',
    css: `.r { display: flex; width: 300px } .a { flex: 1 } .b { width: 100px; flex-shrink: 0 }`,
    root: el('root', el('r', text('a', 20), el('b'))),
  },
  {
    name: 'flex/text-min-width-auto',
    css: `.r { display: flex; width: 100px } .a { flex: 1 } .b { width: 80px; flex-shrink: 0 }`,
    root: el('root', el('r', text('a', 5), el('b'))),
    notes: 'min-width: auto keeps the text item at its min-content width (30): the row overflows.',
  },
  {
    name: 'text/min-content-grid-track',
    css: `.g { display: grid; grid-template-columns: min-content 1fr; width: 300px } .b { height: 10px }`,
    root: el('root', el('g', text('a', 4), el('b'))),
  },
  {
    name: 'text/width-min-content',
    css: `.a { width: min-content }`,
    root: el('root', text('a', 6)),
  },
  {
    name: 'text/fit-content-in-narrow-box',
    css: `.w { width: 40px } .a { width: fit-content }`,
    root: el('root', el('w', text('a', 5))),
  },
  {
    name: 'text/flex-wrap-items-at-min-content',
    css: `.r { display: flex; flex-wrap: wrap; width: 70px; gap: 5px } .a { flex: 1 }`,
    root: el('root', el('r', text('a', 3), text('a', 1), text('a', 2))),
  },
  {
    name: 'flex/text-min-width-zero',
    css: `.r { display: flex; width: 100px } .a { flex: 1; min-width: 0 } .b { width: 80px; flex-shrink: 0 }`,
    root: el('root', el('r', text('a', 5), el('b'))),
  },
  {
    name: 'flex/column-text-fit',
    css: `.c { display: flex; flex-direction: column; align-items: flex-start; width: 200px }`,
    root: el('root', el('c', text('t', 3), text('t', 10))),
  },
  {
    name: 'flex/column-flex-1-auto-height',
    css: `.c { display: flex; flex-direction: column; width: 200px } .a { flex: 1; height: 48px } .b { height: 10px }`,
    root: el('root', el('c', el('a'), el('b'))),
    notes: 'X5 K2a: Chrome collapses flex: 1 (basis 0) to 0 in a column without a height; Taffy 0.16 keeps 48.',
  },
  {
    name: 'flex/row-aspect-ratio-flex-1',
    css: `.r { display: flex; width: 300px } .i { flex: 1; aspect-ratio: 1 }`,
    root: el('root', el('r', ...many(3, 'i'))),
    notes: 'X5: a row of square thumbnails in a row without a height.',
  },
]

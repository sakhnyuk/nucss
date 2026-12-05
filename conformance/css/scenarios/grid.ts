// Grid: track sizing (fixed, fr, auto, minmax, %), repeat() incl. auto-fill / auto-fit, placement (spans, lines,
// named areas, auto-flow row / column / dense), gaps, alignment, implicit tracks.
import { el, many, text, type CssScenario } from '../types'

export const grid: CssScenario[] = [
  {
    name: 'grid/fixed-tracks',
    css: `.g { display: grid; grid-template-columns: 100px 50px; grid-template-rows: 30px 40px }`,
    root: el('root', el('g', ...many(4, 'i'))),
  },
  {
    name: 'grid/fr',
    css: `.g { display: grid; grid-template-columns: 1fr 2fr 1fr; grid-template-rows: 1fr 3fr; height: 100px }`,
    root: el('root', el('g', ...many(6, 'i'))),
  },
  {
    name: 'grid/auto-and-fr-with-text',
    css: `.g { display: grid; grid-template-columns: auto 1fr; width: 300px }`,
    root: el('root', el('g', text('t', 3), el('i'), text('t', 2), text('t', 4))),
  },
  {
    name: 'grid/minmax',
    css: `.g { display: grid; grid-template-columns: minmax(100px, 1fr) minmax(50px, 80px) minmax(0, 2fr); height: 20px }`,
    root: el('root', el('g', ...many(3, 'i'))),
  },
  {
    name: 'grid/percent-tracks',
    css: `.g { display: grid; grid-template-columns: 25% 50%; grid-template-rows: 10% 20px; width: 200px; height: 100px }`,
    root: el('root', el('g', ...many(4, 'i'))),
  },
  {
    name: 'grid/repeat',
    css: `.g { display: grid; grid-template-columns: repeat(2, 50px 1fr); grid-template-rows: repeat(2, 25px) }`,
    root: el('root', el('g', ...many(8, 'i'))),
  },
  {
    name: 'grid/repeat-auto-fill',
    css: `.g { display: grid; grid-template-columns: repeat(auto-fill, minmax(100px, 1fr)); width: 450px; grid-auto-rows: 20px }`,
    root: el('root', el('g', ...many(3, 'i'))),
    notes: '4 tracks of 112.5; the fourth stays empty.',
  },
  {
    name: 'grid/repeat-auto-fit',
    css: `.g { display: grid; grid-template-columns: repeat(auto-fit, minmax(100px, 1fr)); width: 450px; grid-auto-rows: 20px }`,
    root: el('root', el('g', ...many(3, 'i'))),
    notes: 'The empty fourth track collapses: 3 tracks of 150.',
  },
  {
    name: 'grid/repeat-auto-fill-gap',
    css: `.g { display: grid; grid-template-columns: repeat(auto-fill, 70px); gap: 10px; width: 300px; grid-auto-rows: 20px }`,
    root: el('root', el('g', ...many(5, 'i'))),
  },
  {
    name: 'grid/span',
    css: `.g { display: grid; grid-template-columns: repeat(3, 60px); grid-auto-rows: 30px }
          .w { grid-column: span 2 } .t { grid-row: span 2 }`,
    root: el('root', el('g', el('i w'), el('i t'), el('i'), el('i'), el('i'))),
  },
  {
    name: 'grid/line-placement',
    css: `.g { display: grid; grid-template-columns: repeat(4, 50px); grid-template-rows: repeat(3, 20px) }
          .a { grid-column: 2 / 4; grid-row: 1 / 3 } .b { grid-column: -2 / -1; grid-row: 3 } .c { grid-column-start: 1 }`,
    root: el('root', el('g', el('a'), el('b'), el('c'), el('i'))),
  },
  {
    name: 'grid/named-areas',
    css: `.g { display: grid; grid-template-columns: 80px 1fr; grid-template-rows: 30px 1fr 20px; height: 200px;
               grid-template-areas: "head head" "side main" "foot foot" }
          .h { grid-area: head } .s { grid-area: side } .m { grid-area: main } .f { grid-area: foot }`,
    root: el('root', el('g', el('f'), el('m'), el('s'), el('h'))),
  },
  {
    name: 'grid/auto-flow-column',
    css: `.g { display: grid; grid-auto-flow: column; grid-template-rows: repeat(2, 40px); grid-auto-columns: 60px }`,
    root: el('root', el('g', ...many(5, 'i'))),
  },
  {
    name: 'grid/auto-flow-dense',
    css: `.g { display: grid; grid-template-columns: repeat(3, 50px); grid-auto-rows: 20px; grid-auto-flow: row dense }
          .w { grid-column: span 2 }`,
    root: el('root', el('g', el('i'), el('w'), el('i'), el('i'), el('w'), el('i'))),
  },
  {
    name: 'grid/auto-flow-sparse',
    css: `.g { display: grid; grid-template-columns: repeat(3, 50px); grid-auto-rows: 20px }
          .w { grid-column: span 2 }`,
    root: el('root', el('g', el('i'), el('w'), el('i'), el('i'), el('w'), el('i'))),
  },
  {
    name: 'grid/gap',
    css: `.g { display: grid; grid-template-columns: 1fr 1fr 1fr; grid-auto-rows: 30px; gap: 10px 20px; width: 340px }`,
    root: el('root', el('g', ...many(5, 'i'))),
  },
  {
    name: 'grid/justify-align-items',
    css: `.g { display: grid; grid-template-columns: 100px 100px; grid-template-rows: 60px 60px;
               justify-items: center; align-items: end } .i { width: 40px; height: 20px } .s { width: auto; height: auto }`,
    root: el('root', el('g', el('i'), el('i'), el('s'), el('i'))),
  },
  {
    name: 'grid/justify-align-self',
    css: `.g { display: grid; grid-template-columns: 100px 100px; grid-template-rows: 60px 60px }
          .i { width: 40px; height: 20px } .a { justify-self: end } .b { align-self: center }
          .c { justify-self: center; align-self: start } .d { justify-self: stretch; width: auto }`,
    root: el('root', el('g', el('i a'), el('i b'), el('i c'), el('i d'))),
  },
  {
    name: 'grid/justify-align-content',
    css: `.g { display: grid; grid-template-columns: 50px 50px; grid-template-rows: 20px 20px; width: 300px; height: 100px;
               justify-content: space-between; align-content: center }`,
    root: el('root', el('g', ...many(4, 'i'))),
  },
  {
    name: 'grid/implicit-rows',
    css: `.g { display: grid; grid-template-columns: 100px 100px; grid-template-rows: 30px; grid-auto-rows: minmax(25px, auto) }`,
    root: el('root', el('g', el('i'), el('i'), el('i'), text('t', 10), el('i'))),
  },
  {
    name: 'grid/fr-min-content',
    css: `.g { display: grid; grid-template-columns: 1fr 1fr; width: 100px }`,
    root: el('root', el('g', text('t', 3), el('i'))),
    notes: '1fr has an automatic minimum: the text column is at least its min-content width (one word, 30).',
  },
  {
    name: 'grid/item-margins-padding',
    css: `.g { display: grid; grid-template-columns: 100px 100px; grid-auto-rows: 50px; padding: 10px; border: 2px solid }
          .i { margin: 5px 10px } .p { padding: 4px; margin-left: auto; width: 20px }`,
    root: el('root', el('g', el('i'), el('p'), el('i'))),
  },
  {
    name: 'order/grid',
    css: `.g { display: grid; grid-template-columns: repeat(3, 40px); grid-auto-rows: 10px } .a { order: 1 } .b { order: -2 } .c { order: -1 }`,
    root: el('root', el('g', el('a'), el('b'), el('x'), el('c'))),
    notes: 'Auto-placement follows order-modified document order: .b, .c, .x, .a.',
  },
]

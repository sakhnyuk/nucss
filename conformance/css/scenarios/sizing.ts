// Intrinsic size keywords (CSS Sizing 3 §3.2) and `stretch` (CSS Sizing 4) for sizes and flex bases. Text leaves:
// min-content is one word (30), max-content all words on one line. `fit-content(<length-percentage>)` and
// `fit-content(calc(…))` in a size are not here: Chrome 158 doesn't take them outside grid tracks (the declaration is
// dropped, `width` stays auto); the engine follows CSS Sizing 3 and its own tests check them
// (crates/nucss-engine/tests/css.rs).
import { el, text, type CssScenario } from '../types'

export const sizing: CssScenario[] = [
  {
    name: 'sizing/width-keywords-block',
    css: `.w { width: 300px } .a { width: max-content } .b { width: min-content } .c { width: fit-content }
          .s { width: stretch; margin: 0 10px; height: 10px }`,
    root: el('w', el('a', text('t', 5)), el('b', text('t', 5)), el('c', text('t', 20)), el('c', text('t', 3)), el('s')),
    notes: 'max-content 150, min-content 30, fit-content clamps the available 300 to [min-content, max-content] (300, then 90), stretch 280.',
  },
  {
    name: 'sizing/width-keywords-leaf',
    css: `.w { width: 300px } .a { width: max-content } .b { width: min-content } .c { width: fit-content }`,
    root: el('w', text('a', 5), text('b', 5), text('c', 5)),
  },
  {
    name: 'sizing/height-keywords',
    css: `.k { height: 10px } .a { height: min-content; width: 50px } .b { height: max-content; width: 50px } .c { height: fit-content; width: 50px }
          .d { height: 5px; width: 50px }`,
    root: el('root', el('a', el('k'), el('k')), el('b', el('k')), el('c', el('k'), el('k'), el('k')), el('d')),
    notes: 'In the block axis min-content, max-content and fit-content are the content height.',
  },
  {
    name: 'sizing/flex-basis-keywords',
    css: `.r { display: flex; width: 400px; height: 20px } .a { flex-basis: max-content; flex-shrink: 0 } .b { flex-basis: min-content; flex-shrink: 0 }
          .c { flex-basis: fit-content; flex-shrink: 0 }`,
    root: el('root', el('r', text('a', 3), text('b', 3), text('c', 2))),
  },
  {
    name: 'sizing/flex-items-width-keywords',
    css: `.r { display: flex; width: 100px; align-items: flex-start } .a { width: max-content } .b { width: min-content; flex-shrink: 0 }`,
    root: el('root', el('r', text('a', 4), text('b', 4))),
    notes: 'width: max-content is the flex base size; the item can still shrink down to its min-content.',
  },
  {
    name: 'sizing/grid-item-width-keywords',
    css: `.g { display: grid; grid-template-columns: 200px; grid-auto-rows: 20px } .a { width: max-content } .b { width: min-content }
          .c { width: fit-content }`,
    root: el('root', el('g', text('a', 3), text('b', 3), text('c', 8))),
  },
  {
    name: 'sizing/stretch-in-flex-column',
    css: `.col { display: flex; flex-direction: column; align-items: flex-start; width: 300px } .s { width: stretch; height: 10px; margin-left: 20px }
          .t { height: 10px; width: 40px }`,
    root: el('root', el('col', el('s'), el('t'))),
    notes: 'stretch fills the containing block less the margins, though the column aligns items to the start.',
  },
  {
    name: 'sizing/width-keywords-in-flex-column',
    css: `.col { display: flex; flex-direction: column; width: 300px } .a { width: min-content } .b { width: max-content }
          .c { width: fit-content } .n { height: 5px }`,
    root: el('root', el('col', el('a', text('t', 5)), el('b', text('t', 5)), el('c', text('t', 20)), el('n'))),
    notes: 'A column item sized by a keyword in the cross axis: its height follows its content at that width (5 lines at min-content).',
  },
  {
    name: 'sizing/min-max-stretch',
    css: `.w { width: 300px; height: 200px; display: flex; flex-direction: column; align-items: flex-start }
          .a { min-width: stretch; height: 10px; margin: 0 20px 0 10% }
          .b { width: 500px; max-width: stretch; height: 10px; padding: 0 5px; border-left: 3px solid }
          .c { flex: none; height: 10px; max-height: stretch; min-height: stretch; margin-top: 4px }
          .k { display: block; width: 200px } .d { min-width: stretch; height: 10px; margin-left: 15px; box-sizing: border-box; padding: 0 10px }`,
    root: el('root', el('w', el('a'), el('b'), el('c')), el('k', el('d'))),
    notes:
      'stretch in a limit is the containing block less the margins: .a at least 300 - 20 - 30, .b at most 300 (content box: less padding and border), ' +
      '.c between the column\'s 200 - 4 and that; in a block .d fills 200 - 15.',
  },
  {
    name: 'sizing/padded-text-wraps-in-content-box',
    css: `.col { display: flex; flex-direction: column; width: 342px } .blk { width: 342px }
          .t { padding: 0 16px } .u { padding: 4px 15px; border-left: 3px solid; border-right: 2px solid }`,
    root: el('root', el('col', text('t', 11), text('u', 11), text('t', 10)), el('blk', text('t', 11))),
    notes:
      'A text with horizontal padding (and border) wraps at its content box: 11 words of 30 (330) fit the 342 border box ' +
      'but not the 310 / 307 content box, so two lines; 10 words (300) fit 310, one line. Column items and a block child.',
  },
  {
    name: 'sizing/calc-without-percent-in-auto-height-parent',
    css: `.w { width: 200px } .k { height: 100px } .h { height: calc(10px + 2rem) } .mn { min-height: calc(20px * 3 + 1rem) }
          .mx { max-height: max(30px, 1rem) } .p { height: calc(10px + 10%) }
          .col { display: flex; flex-direction: column } .fb { flex-basis: calc(10px + 2rem); flex-shrink: 0 }`,
    root: el('root', el('w', el('h', el('k'))), el('w', el('mn', el('k'))), el('w', el('mx', el('k'))), el('w', el('p', el('k'))),
      el('w col', el('fb', el('k')))),
    notes: 'A calc() of lengths is a length though the parent has no height (42, 116, 30, and a 42 flex basis in a column); one with a percentage behaves as auto (100).',
  },
  {
    name: 'sizing/calc-size-in-auto-height-parent',
    css: `.w { width: 200px } .k { height: 100px } .half { height: calc-size(auto, size / 2) } .pct { height: calc-size(auto, size + 10%) }
          .col { display: flex; flex-direction: column }`,
    root: el('root', el('w', el('half', el('k'))), el('w col', el('half', el('k'))), el('w', el('w', el('half', el('k')))),
      el('w', el('pct', el('k')))),
    notes: 'calc-size(auto, size / 2) is 50 and so is its parent, in a block, a flex column and nested twice; with a percentage it behaves as auto (100).',
  },
  {
    name: 'sizing/calc-size-flex-item-automatic-minimum',
    css: `.k { height: 100px } .kw { width: 100px; height: 10px } .half { height: calc-size(auto, size / 2) } .col { display: flex; flex-direction: column }
          .h300 { height: 300px } .m0 { min-height: 0 } .hh { height: calc-size(50px, size) } .row { display: flex; height: 30px }
          .w { width: calc-size(auto, size / 2) }`,
    root: el('root', el('col', el('half', el('k'))), el('col h300', el('half', el('k'))), el('col', el('half m0', el('k'))),
      el('col', el('hh', el('k'))), el('row', el('w', el('kw')))),
    notes: 'A flex item whose main size is a calc-size() of auto has no specified size suggestion: its automatic minimum is its ' +
      'content (100, also in a column of a definite height; 50 with min-height: 0). With a length basis it has one (50). ' +
      'In a row the same for the width (100).',
  },
  {
    name: 'sizing/calc-size-auto-is-no-percentage-basis',
    css: `.k { height: 100px } .h300 { height: 300px } .pc { height: calc-size(auto, size / 2); overflow: hidden } .q { height: 50% }`,
    root: el('root', el('', el('pc', el('q', el('k')))), el('h300', el('pc', el('q', el('k'))))),
    notes: 'A box whose height is a calc-size() of auto (50) is no percentage basis for its children: a 50% height behaves as auto (100).',
  },
]

// Intrinsic size keywords (CSS Sizing 3 §3.2) and `stretch` (CSS Sizing 4) for sizes and flex bases. Text leaves:
// min-content is one word (30), max-content all words on one line. `fit-content(<length-percentage>)` and
// `fit-content(calc(…))` in a size are not here: Chrome 158 doesn't take them outside grid tracks (the declaration is
// dropped, `width` stays auto); the engine follows CSS Sizing 3 and its own tests check them
// (crates/nucss-engine/tests/css.rs).
import { el, text, type CssScenario } from '../types'

export const sizing: CssScenario[] = [
  {
    name: 'sizing/calc-size-flex-nested-padding',
    css: `.column { display: flex; flex-direction: column; width: 300px; height: 400px }
          .box { display: flex; flex-direction: column; height: calc-size(auto, size + 10px); padding: 5px }
          .row { display: flex; flex-direction: row; align-items: center; gap: 6px }
          .col { display: flex; flex-direction: column; flex: 1 }
          .inner { height: 30px }`,
    root: el('column', el('box', el('row', el('col', el('inner'))))),
  },
  {
    name: 'sizing/calc-size-grid-ratio',
    css: `.grid { display: grid; grid-template-columns: repeat(2, 200px); grid-auto-rows: 120px; align-items: start; justify-items: start }
          .a, .b { width: 100px; aspect-ratio: 2 }
          .a { height: calc-size(auto, size + 10px) } .b { height: calc-size(auto, size + 30px) }
          .c, .d { height: 50px; aspect-ratio: 2 }
          .c { width: calc-size(auto, size + 10px) } .d { width: calc-size(auto, size / 2) }`,
    root: el('root', el('grid', el('a'), el('b'), el('c'), el('d'))),
  },
  {
    name: 'sizing/calc-size-flex-content-box',
    css: `.row, .column { display: flex; width: 240px; height: 140px }
          .column { flex-direction: column }
          .a, .b, .c, .d { box-sizing: content-box; flex: none; min-width: 0; min-height: 0; padding: 6px 10px; border: 2px solid black }
          .a { width: calc-size(auto, size) } .b { width: calc-size(auto, size / 2) }
          .c { height: calc-size(auto, size) } .d { height: calc-size(auto, size / 2) }
          .k { width: 80px; height: 40px }`,
    root: el('root', el('row', el('a'), el('b', el('k'))), el('column', el('c'), el('d', el('k')))),
  },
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
  {
    name: 'sizing/calc-size-flex-row-stretch',
    css: `.row { display: flex; height: 120px } .item { width: 70px }
          .same { height: calc-size(auto, size) } .half { height: calc-size(auto, size / 2) }
          .short { height: 24px } .tall { height: 160px }`,
    root: el('root', el('row', el('item'), el('item same'), el('item half'), el('item half', el('short')), el('item half', el('tall')))),
  },
  {
    name: 'sizing/calc-size-flex-column-stretch',
    css: `.col { display: flex; flex-direction: column; width: 240px; padding: 8px; align-items: stretch }
          .item { height: 20px; margin: 0 30px 0 10px } .same { width: calc-size(auto, size) }
          .half { width: calc-size(auto, size / 2) } .small { width: 36px } .wide { width: 280px }`,
    root: el('root', el('col', el('item'), el('item same'), el('item half', el('small')), el('item half', el('wide')))),
  },
  {
    name: 'sizing/calc-size-flex-cross-alignment',
    css: `.row { display: flex; height: 100px; align-items: flex-start }
          .item { width: 60px; height: calc-size(auto, size + 8px) } .k { height: 22px }
          .stretch { align-self: stretch } .center { align-self: center } .push { margin-top: auto }`,
    root: el('root', el('row', el('item', el('k')), el('item stretch', el('k')), el('item center', el('k')),
      el('item stretch push', el('k')))),
  },
  {
    name: 'sizing/calc-size-flex-cross-limits',
    css: `.row { display: flex; height: 160px } .item { width: 50px; margin: 6px 0 14px; height: calc-size(auto, size / 2) }
          .floor { min-height: 84px } .cap { max-height: 90px } .tight { max-height: 52px }
          .pad { padding: 8px 0; border-top: 4px solid } .border { box-sizing: border-box }`,
    root: el('root', el('row', el('item'), el('item floor'), el('item cap'), el('item tight'), el('item pad'), el('item pad border'))),
  },
  {
    name: 'sizing/calc-size-flex-line-height',
    css: `.row { display: flex; width: 200px; flex-wrap: wrap; row-gap: 10px }
          .a, .b, .item { width: 100px } .a { height: 64px } .b { height: 112px }
          .item { height: calc-size(auto, size / 2) } .k { height: 20px }`,
    root: el('root', el('row', el('a'), el('item', el('k')), el('b'), el('item', el('k')))),
    notes: 'Two lines with different cross sizes set by siblings, in a container with no specified height.',
  },
  {
    name: 'sizing/calc-size-flex-column-wrap-text',
    css: `.col { display: flex; flex-direction: column; width: 240px }
          .half { width: calc-size(auto, size / 2) } .start { align-self: flex-start }`,
    root: el('root', el('col', el('half', text('t', 6)), el('half start', text('t', 6)), el('half', text('t', 10)))),
    notes: 'The used width affects line wrapping and the main size of the column.',
  },
  {
    name: 'sizing/calc-size-flex-cross-percentages',
    css: `.row { display: flex; height: 160px } .item { width: 80px; margin: 10px 0; height: calc-size(auto, size / 2 + 10%) }
          .start { align-self: flex-start } .child { height: 50% } .k { height: 20px }`,
    root: el('root', el('row', el('item', el('child', el('k'))), el('item start', el('child', el('k'))))),
    notes: 'Distinguish the auto basis, the percentage in the expression and the percentage height of a child.',
  },
  {
    name: 'sizing/calc-size-flex-both-axes-minimum',
    css: `.row { display: flex; height: 120px } .item { width: calc-size(auto, size / 2); height: calc-size(auto, size / 2) }
          .zero { min-width: 0 } .k { width: 96px; height: 28px }`,
    root: el('root', el('row', el('item', el('k')), el('item zero', el('k')))),
  },
  {
    name: 'sizing/calc-size-grid-area',
    css: `.grid { display: grid; grid-template-columns: 100px 180px; grid-template-rows: 80px 120px; gap: 12px }
          .item { width: calc-size(auto, size / 2); height: calc-size(auto, size / 2) }
          .k { width: 36px; height: 24px } .big { width: 210px; height: 150px }`,
    root: el('root', el('grid', el('item'), el('item', el('k')), el('item', el('big')), el('item'))),
  },
  {
    name: 'sizing/calc-size-grid-span',
    css: `.grid { display: grid; width: 380px; grid-template-columns: 60px 1fr 2fr; grid-auto-rows: 60px; gap: 10px }
          .item { grid-column: 2 / 4; grid-row: span 2; margin: 4px 20px 6px 10px;
                  width: calc-size(auto, size - 12px); height: calc-size(auto, size / 2) }`,
    root: el('root', el('grid', el('item'))),
    notes: 'The item spans two fractional columns and two implicit rows, including the intervening gaps.',
  },
  {
    name: 'sizing/calc-size-grid-self-alignment',
    css: `.grid { display: grid; grid-template-columns: repeat(3, 140px); grid-auto-rows: 100px; align-items: start; justify-items: start }
          .item { width: calc-size(auto, size + 8px); height: calc-size(auto, size + 6px) }
          .x { justify-self: stretch } .y { align-self: stretch } .push { margin-left: auto; margin-bottom: auto }
          .k { width: 40px; height: 20px }`,
    root: el('root', el('grid', el('item', el('k')), el('item x', el('k')), el('item y', el('k')),
      el('item x y', el('k')), el('item x y push', el('k')))),
  },
  {
    name: 'sizing/calc-size-grid-limits',
    css: `.grid { display: grid; grid-template-columns: repeat(3, 150px); grid-auto-rows: 120px }
          .item { width: calc-size(auto, size / 2); height: calc-size(auto, size / 2); padding: 6px; border: 2px solid }
          .border { box-sizing: border-box } .limits { max-width: 96px; min-height: 80px }`,
    root: el('root', el('grid', el('item'), el('item border'), el('item limits'))),
  },
  {
    name: 'sizing/calc-size-grid-percentages',
    css: `.grid { display: grid; width: 400px; grid-template-columns: 160px 1fr; grid-template-rows: 120px; gap: 20px }
          .item { margin: 10px 5%; width: calc-size(auto, size / 2 + 10%); height: calc-size(auto, size - 10%) }
          .child { width: 50%; height: 50% }`,
    root: el('root', el('grid', el('item', el('child')), el('item', el('child')))),
  },
]

// Right-to-left layout, flow-relative logical properties, `dir` attribute and `:dir()` selectors against Chrome.
import { el, many, scroll, type CNode, type CssScenario } from '../types'

const withDir = (dir: string, node: CNode): CNode => ({ ...node, attrs: { ...node.attrs, dir } })

export const rtl: CssScenario[] = [
  // ---- Flexbox RTL ----
  {
    name: 'rtl/flex-row-and-reverse',
    css: `.root { display: flex; flex-direction: column; gap: 10px }
          .row { direction: rtl; display: flex; flex-direction: row; gap: 8px; padding-inline: 12px 4px }
          .rev { direction: rtl; display: flex; flex-direction: row-reverse; gap: 8px }
          .a { width: 60px; height: 24px }
          .b { width: 90px; height: 24px }
          .c { width: 40px; height: 24px }`,
    root: el('root', el('row', el('a'), el('b'), el('c')), el('rev', el('a'), el('b'), el('c'))),
  },
  {
    name: 'rtl/flex-justify-content',
    css: `.root { display: flex; flex-direction: column; gap: 6px; direction: rtl }
          .r { display: flex; height: 24px; gap: 8px }
          .fs { justify-content: flex-start }
          .fe { justify-content: flex-end }
          .st { justify-content: start }
          .en { justify-content: end }
          .sb { justify-content: space-between }
          .c { width: 60px }`,
    root: el(
      'root',
      el('r fs', el('c'), el('c')),
      el('r fe', el('c'), el('c')),
      el('r st', el('c'), el('c')),
      el('r en', el('c'), el('c')),
      el('r sb', el('c'), el('c'), el('c')),
    ),
  },
  {
    name: 'rtl/flex-column-align-and-wrap',
    css: `.root { display: flex; flex-direction: column; gap: 10px; direction: rtl }
          .col { display: flex; flex-direction: column; height: 70px; align-items: start }
          .col-end { display: flex; flex-direction: column; height: 70px; align-items: end }
          .wrap { display: flex; flex-direction: row; flex-wrap: wrap; width: 200px; gap: 10px }
          .wrap-rev { display: flex; flex-direction: row; flex-wrap: wrap-reverse; width: 200px; gap: 10px }
          .i { width: 80px; height: 20px }
          .self-end { align-self: end }`,
    root: el(
      'root',
      el('col', el('i'), el('i self-end')),
      el('col-end', el('i')),
      el('wrap', ...many(4, 'i')),
      el('wrap-rev', ...many(4, 'i')),
    ),
  },
  {
    name: 'rtl/flex-margin-inline-auto',
    css: `.root { direction: rtl; display: flex; flex-direction: column; gap: 8px }
          .row { display: flex; height: 30px }
          .a { width: 50px }
          .b { width: 70px; margin-inline-start: auto }
          .c { width: 70px; margin-inline-end: auto }`,
    root: el('root', el('row', el('a'), el('b')), el('row', el('c'), el('a'))),
  },
  {
    name: 'rtl/flex-self-start-end-mixed-dir',
    css: `.box { direction: rtl; display: flex; flex-direction: column; gap: 6px; padding: 8px; width: 300px }
          .rtl-child { width: 80px; height: 20px; align-self: self-start }
          .ltr-child { direction: ltr; width: 80px; height: 20px; align-self: self-start }
          .ltr-end { direction: ltr; width: 80px; height: 20px; align-self: self-end }`,
    root: el('root', el('box', el('rtl-child'), el('ltr-child'), el('ltr-end'))),
  },

  // ---- Grid RTL ----
  {
    name: 'rtl/grid-columns-and-placement',
    css: `.g { direction: rtl; display: grid; grid-template-columns: 80px 1fr 120px; gap: 10px; padding-inline: 16px 8px }
          .c { height: 30px }
          .span { grid-column: 1 / 3; height: 30px }`,
    root: el('root', el('g', ...many(3, 'c'), el('span'), el('c'))),
  },
  {
    name: 'rtl/grid-template-areas',
    css: `.g { direction: rtl; display: grid; grid-template-columns: 100px 1fr 80px; grid-template-rows: 40px 60px; gap: 8px;
               grid-template-areas: "nav main aside" "nav foot foot" }
          .nav { grid-area: nav }
          .main { grid-area: main }
          .aside { grid-area: aside }
          .foot { grid-area: foot }`,
    root: el('root', el('g', el('nav'), el('main'), el('aside'), el('foot'))),
  },
  {
    name: 'rtl/grid-justify-items-self-content',
    css: `.root { direction: rtl; display: flex; flex-direction: column; gap: 10px }
          .g1 { display: grid; grid-template-columns: 120px 120px; justify-content: start; justify-items: start; gap: 8px }
          .g2 { display: grid; grid-template-columns: 120px 120px; justify-content: end; justify-items: end; gap: 8px }
          .a { width: 40px; height: 20px }
          .b { width: 50px; height: 20px; justify-self: end }
          .c { width: 50px; height: 20px; justify-self: start }`,
    root: el('root', el('g1', el('a'), el('b')), el('g2', el('a'), el('c'))),
  },

  // ---- Block & Positioned RTL ----
  {
    name: 'rtl/block-children-and-overconstrained-margins',
    css: `.box { direction: rtl; width: 300px }
          .a { width: 100px; height: 24px }
          .b { width: 100px; height: 24px; margin-left: 20px; margin-right: 30px }
          .c { width: 100px; height: 24px; margin-inline-start: 40px }
          .d { width: 100px; height: 24px; margin-inline: auto }`,
    root: el('root', el('box', el('a'), el('b'), el('c'), el('d'))),
  },
  {
    name: 'rtl/position-relative-left-and-right',
    css: `.box { direction: rtl; width: 300px }
          .a { position: relative; width: 80px; height: 24px; left: 20px; right: 35px }
          .b { position: relative; width: 80px; height: 24px; inset-inline-start: 15px }
          .c { position: relative; width: 80px; height: 24px; inset-inline-end: 25px }`,
    root: el('root', el('box', el('a'), el('b'), el('c'))),
  },
  {
    name: 'rtl/position-absolute-insets-and-overconstrained',
    css: `.box { direction: rtl; position: relative; width: 300px; height: 180px; padding-inline: 10px 20px }
          .s { position: absolute; inset-inline-start: 12px; top: 10px; width: 60px; height: 20px }
          .e { position: absolute; inset-inline-end: 14px; top: 40px; width: 60px; height: 20px }
          .both { position: absolute; left: 20px; right: 30px; top: 70px; width: 80px; height: 20px }
          .stretch { position: absolute; inset-inline: 15px 25px; top: 100px; height: 20px }
          .stat { position: absolute; width: 50px; height: 20px }`,
    root: el('root', el('box', el('s'), el('e'), el('both'), el('stretch'), el('stat'))),
  },
  {
    name: 'rtl/position-absolute-static-in-flex',
    css: `.box { direction: rtl; position: relative; display: flex; justify-content: flex-start; align-items: center; width: 300px; height: 100px }
          .abs { position: absolute; width: 60px; height: 30px }`,
    root: el('root', el('box', el('abs'))),
  },
  {
    name: 'rtl/position-fixed-in-rtl-root',
    css: `.root { direction: rtl }
          .f1 { position: fixed; inset-inline-start: 16px; top: 20px; width: 80px; height: 30px }
          .f2 { position: fixed; inset-inline-end: 24px; top: 60px; width: 80px; height: 30px }`,
    root: el('root', el('f1'), el('f2')),
  },

  // ---- Logical Properties & Cascade Order ----
  {
    name: 'rtl/logical-vs-physical-order',
    css: `.root { display: flex; flex-direction: column; gap: 6px }
          .ltr { direction: ltr }
          .rtl { direction: rtl }
          .p-then-l { width: 120px; height: 30px; padding-left: 10px; padding-inline-start: 24px; box-sizing: border-box }
          .l-then-p { width: 120px; height: 30px; padding-inline-start: 24px; padding-left: 10px; box-sizing: border-box }
          .inner { width: 100%; height: 100% }`,
    root: el(
      'root',
      el('ltr', el('p-then-l', el('inner')), el('l-then-p', el('inner'))),
      el('rtl', el('p-then-l', el('inner')), el('l-then-p', el('inner'))),
    ),
  },
  {
    name: 'rtl/logical-border-widths-and-margins',
    css: `.root { display: flex; flex-direction: column; gap: 6px }
          .rtl { direction: rtl }
          .card { width: 200px; height: 40px; border-inline-start: 6px solid black; border-inline-end: 2px solid black;
                  margin-inline: 10px 30px; padding-inline: 12px 4px; box-sizing: border-box }
          .inner { width: 100%; height: 100% }`,
    root: el('root', el('card', el('inner')), el('rtl', el('card', el('inner')))),
  },
  {
    name: 'rtl/logical-var-calc-and-iacvt',
    css: `:root { --s: 16px; --bad: bogus; --dir: rtl }
          .root { display: flex; flex-direction: column; gap: 6px }
          .a { direction: var(--dir); width: 200px; height: 30px; padding-inline-start: calc(var(--s) + 8px); box-sizing: border-box }
          .b { direction: rtl; width: 200px; height: 30px; padding-left: 14px; padding-inline-start: var(--bad); box-sizing: border-box }
          .c { direction: ltr; width: 200px; height: 30px; padding-left: 14px; padding-inline-start: var(--bad); box-sizing: border-box }
          .in { width: 100%; height: 100% }`,
    root: el('root', el('a', el('in')), el('b', el('in')), el('c', el('in'))),
  },
  {
    name: 'rtl/logical-initial-inherit-and-revert-layer',
    css: `@layer base, theme;
          .root { display: flex; flex-direction: column; gap: 6px }
          .parent { direction: rtl; padding-left: 8px; padding-right: 22px }
          .inh { width: 160px; height: 24px; padding-inline-start: inherit; box-sizing: border-box }
          .init { direction: rtl; width: 160px; height: 24px; padding-left: 12px; padding-inline-start: initial; box-sizing: border-box }
          @layer base { .rev { width: 160px; height: 24px; padding-left: 10px; padding-right: 14px; box-sizing: border-box } }
          @layer theme { .rev { padding-inline-start: 28px; padding-left: revert-layer } }
          .in { width: 100%; height: 100% }`,
    root: el('root', el('parent', el('inh', el('in')), el('rev', el('in'))), el('init', el('in')), el('rev', el('in'))),
  },

  // ---- `dir` Attribute, `:dir()`, `[dir=]` & `document.attrs` ----
  {
    name: 'rtl/dir-attr-and-css-override',
    css: `.root { display: flex; flex-direction: column; gap: 8px }
          .row { display: flex; height: 24px }
          .force-ltr { direction: ltr }
          .rev-dir { direction: revert }
          .box { width: 50px; height: 24px }`,
    root: el(
      'root',
      withDir('rtl', el('row', el('box'))),
      withDir('rtl', el('row force-ltr', el('box'))),
      withDir('rtl', el('row rev-dir', el('box'))),
    ),
  },
  {
    name: 'rtl/dir-pseudo-and-attr-selectors',
    css: `.root { display: flex; flex-direction: column; gap: 6px }
          .item { width: 40px; height: 20px }
          .item:dir(rtl) { width: 120px }
          .item:dir(ltr) { height: 30px }
          .tw:where(:dir(rtl), [dir="rtl"], [dir="rtl"] *) { margin-inline-start: 20px }
          .css-only { direction: rtl; width: 40px; height: 20px }
          .css-only:dir(rtl) { width: 180px }`,
    root: el(
      'root',
      withDir('rtl', el('wrap', el('item tw'), withDir('ltr', el('item tw')))),
      el('css-only'),
    ),
  },
  {
    name: 'rtl/document-dir-rtl',
    document: { attrs: { dir: 'rtl' } },
    css: `.root { display: flex; flex-direction: column; gap: 8px }
          .row { display: flex; height: 24px; gap: 8px }
          .item { width: 60px; height: 24px }
          .item:dir(rtl) { width: 90px }
          .override { width: 60px; height: 24px }
          .override:dir(ltr) { width: 110px }`,
    root: el('root', el('row', el('item'), el('item')), withDir('ltr', el('row', el('override')))),
  },

  // ---- RTL ScrollView ----
  {
    name: 'rtl/scroll-horizontal-row',
    css: `.s { direction: rtl; overflow-x: auto; overflow-y: hidden; width: 200px; height: 60px; display: flex; gap: 10px }
          .c { width: 100px; flex-shrink: 0 }`,
    root: el('root', scroll('s', ...many(4, 'c'))),
  },
  {
    name: 'rtl/scroll-horizontal-border-and-padding',
    css: `.s { direction: rtl; overflow-x: auto; overflow-y: hidden; width: 200px; height: 60px; display: flex; gap: 8px;
               border-inline: 6px solid black; border-block: 2px solid black; padding-inline: 10px 4px; box-sizing: border-box }
          .c { width: 90px; flex-shrink: 0 }`,
    root: el('root', scroll('s', ...many(4, 'c'))),
  },
  {
    name: 'rtl/scroll-vertical-rtl-block',
    css: `.s { direction: rtl; overflow-x: hidden; overflow-y: auto; width: 200px; height: 80px; padding-inline: 12px 4px; box-sizing: border-box }
          .c { width: 70px; height: 40px; margin-bottom: 8px }`,
    root: el('root', scroll('s', ...many(4, 'c'))),
  },
]

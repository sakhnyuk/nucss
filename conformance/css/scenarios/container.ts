// Query containers (CSS Contain 3): size containment of `container-type`, `@container` size queries against the
// nearest fitting container, named containers, and `cq*` units.
import { el, type CssScenario } from '../types'

export const container: CssScenario[] = [
  {
    name: 'container/inline-size-in-flex-row',
    css: `.r { display: flex; width: 300px; align-items: flex-start } .c { container-type: inline-size; padding: 0 5px }
          .g { container-type: inline-size; flex: 1 } .k { width: 100px; height: 10px }`,
    root: el('root', el('r', el('c', el('k')), el('g', el('k')))),
    notes: 'Inline-size containment: the item is sized as if empty (its padding: 10 wide); the growing one fills the rest.',
  },
  {
    name: 'container/size-auto-height',
    css: `.c { container-type: size; width: 100px } .k { height: 30px } .n { height: 5px }`,
    root: el('root', el('c', el('k')), el('n')),
    notes: 'Size containment in both axes: an auto height is as if empty, 0; the child overflows.',
  },
  {
    name: 'container/inline-size-block',
    css: `.c { container-type: inline-size } .k { height: 20px }`,
    root: el('root', el('c', el('k'), el('k'))),
    notes: 'A block container fills its width either way; its height still follows its content.',
  },
  {
    name: 'container/width-query',
    css: `.c { container-type: inline-size; width: 300px } .d { container-type: inline-size; width: 150px }
          .k { height: 10px; width: 10px } @container (min-width: 200px) { .k { width: 50px } } @container (max-width: 199px) { .k { width: 20px } }`,
    root: el('root', el('c', el('k')), el('d', el('k'))),
  },
  {
    name: 'container/named',
    css: `.outer { container-name: outer; container-type: inline-size; width: 400px } .inner { container-type: inline-size; width: 100px }
          .k { width: 10px; height: 10px } @container outer (min-width: 300px) { .k { width: 80px } } @container (min-width: 300px) { .k { height: 30px } }`,
    root: el('root', el('outer', el('inner', el('k')))),
    notes: 'The named query reads .outer (400 wide); the unnamed one the nearest container, .inner (100).',
  },
  {
    name: 'container/height-query',
    css: `.c { container-type: size; width: 100px; height: 120px } .d { container-type: inline-size; height: 120px }
          .k { width: 10px; height: 10px } @container (min-height: 100px) { .k { width: 70px } }`,
    root: el('root', el('c', el('k')), el('d', el('k'))),
    notes: 'A height query needs a size container: in the inline-size one it finds none and does not hold.',
  },
  {
    name: 'container/percentage-container',
    css: `.c { container-type: inline-size; width: 50%; padding-left: 10px } .k { width: 10px; height: 10px }
          @container (min-width: 240px) { .k { width: 90px } }`,
    root: el('root', el('c', el('k'))),
    notes: 'The query reads the content box: 250 wide (50% of 500), padding outside it.',
  },
  {
    name: 'container/nested-queries',
    css: `.o { container-type: inline-size; width: 400px } .i { container-type: inline-size; width: 100px }
          @container (min-width: 300px) { .i { width: 320px } } .k { width: 10px; height: 10px }
          @container (min-width: 250px) { .i > .k { width: 60px } }`,
    root: el('root', el('o', el('i', el('k')))),
    notes: '.o (400) makes .i 320 wide; .i then answers .k\'s query: 60.',
  },
  {
    name: 'container/cq-units',
    css: `.c { container-type: inline-size; width: 200px } .k { width: 50cqw; height: 10px; margin-left: 10cqw }
          .s { container-type: size; width: 100px; height: 80px } .h { height: 25cqh; width: 10cqmin }`,
    root: el('root', el('c', el('k')), el('s', el('h'))),
  },
  {
    name: 'container/viewport-units-query',
    css: `.c { container-type: inline-size; width: 300px } .k { width: 10px; height: 10px }
          @container (min-width: 50vw) { .a { width: 50px } } @container (min-width: 70vw) { .b { width: 50px } }
          @container (max-width: 100vh) { .v { width: 50px } } @container (min-width: 60svw) { .s { width: 50px } }`,
    root: el('root', el('c', el('k a'), el('k b'), el('k v'), el('k s'))),
    notes: 'Viewport units of the 500 x 300 viewport: 50vw = 250 and 60svw = 300 hold, 70vw = 350 does not, 100vh = 300 holds.',
  },
  {
    name: 'container/em-rem-query',
    css: `.c { container-type: inline-size; width: 190px; font-size: 20px } .k { width: 10px; height: 10px }
          @container (min-width: 10em) { .a { width: 50px } } @container (min-width: 10rem) { .b { width: 50px } }`,
    root: el('root', el('c', el('k a'), el('k b'))),
    notes: '`em` is the container\'s font size (10em = 200: no), `rem` the root\'s (160: yes).',
  },
  {
    name: 'container/cq-units-query',
    css: `.o { container-type: inline-size; width: 400px } .i { container-type: inline-size; width: 300px }
          .j { container-type: inline-size; width: 300px } .k { width: 10px; height: 10px }
          @container (min-width: 80cqw) { .a { width: 50px } } @container (min-width: 70cqw) { .b { width: 50px } }
          @container (min-width: 75cqw) { .c { width: 50px } }`,
    root: el('root', el('o', el('i', el('k a'), el('k b'))), el('j', el('k c'))),
    notes:
      '`cq*` in a condition are of the query container\'s own container (.o, 400: 80cqw = 320 no, 70cqw = 280 yes), ' +
      'else of the small viewport (500: 75cqw = 375 no); of the container itself all three would hold.',
  },
  {
    name: 'container/style-query',
    css: `.p { --mode: dense } .q { --mode: roomy } .k { width: 10px; height: 10px }
          @container style(--mode: dense) { .k { width: 50px } } @container style(--mode) { .k { height: 20px } }
          @container not style(--mode: dense) { .k { margin-left: 5px } }`,
    root: el('root', el('p', el('k')), el('q', el('k')), el('r', el('k'))),
    notes: 'Every element is a style container: the query reads the parent. .r declares no --mode: style(--mode) is false.',
  },
  {
    name: 'container/style-query-named',
    css: `.card { container-name: card; --mode: dense } .mid { --mode: roomy } .k { width: 10px; height: 10px }
          @container style(--mode: dense) { .k { width: 50px } } @container card style(--mode: dense) { .k { height: 30px } }`,
    root: el('root', el('card', el('mid', el('k')), el('k'))),
    notes: 'Under .mid the unnamed query reads .mid (roomy), the named one .card (dense).',
  },
  {
    name: 'container/style-query-registered',
    css: `@property --size { syntax: '<length>'; inherits: true; initial-value: 0px }
          .c { font-size: 10px; --size: 2em } .d { --size: calc(10px * 2) } .k { width: 10px; height: 10px }
          @container style(--size: 20px) { .k { width: 50px } } @container style(--size) { .k { height: 20px } }`,
    root: el('root', el('c', el('k')), el('d', el('k')), el('e', el('k'))),
    notes: 'A registered property compares computed values: 2em at 10px and calc(10px * 2) are 20px. .e has the initial 0px: style(--size) is false.',
  },
  {
    name: 'container/style-query-and-size',
    css: `.c { container-type: inline-size; width: 300px; --mode: dense } .n { width: 100px; --mode: roomy } .k { width: 10px; height: 10px }
          @container (min-width: 200px) and style(--mode: dense) { .k { width: 50px } }`,
    root: el('root', el('c', el('n', el('k')))),
    notes: 'A query that reads a size takes the nearest size container (.c, dense) for its style() part too, not the parent .n.',
  },
]

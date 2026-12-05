// Cascade checks whose outcome is visible in layout: specificity, source order, structural and relational
// pseudo-classes, combinators, @layer, !important, :where / :is specificity.
import { el, many, type CssScenario } from '../types'

export const cascade: CssScenario[] = [
  {
    name: 'cascade/specificity-and-order',
    css: `.a.b { width: 100px } .b { width: 50px; height: 10px } .c { width: 30px; height: 10px } .c { width: 40px }`,
    root: el('root', el('a b'), el('c')),
  },
  {
    name: 'cascade/nth-child',
    css: `.list > :nth-child(2n) { width: 100px } .i { height: 10px; width: 50px } .list > .i:nth-child(3) { width: 75px }
          .i:nth-last-child(1) { height: 20px } .i:first-child { margin-left: 5px }`,
    root: el('root', el('list', ...many(5, 'i'))),
  },
  {
    name: 'cascade/not',
    css: `.i { height: 10px } .i:not(.x) { width: 60px } .i:not(.x, .y) { margin-left: 10px }`,
    root: el('root', el('i'), el('i x'), el('i y')),
  },
  {
    name: 'cascade/has',
    css: `.card { padding: 4px } .card:has(.badge) { padding: 12px } .card:has(> .big) { width: 200px } .x { height: 10px }
          .badge { height: 5px } .big { height: 20px }`,
    root: el('root', el('card', el('x')), el('card', el('x'), el('badge')), el('card', el('wrap', el('big'))), el('card', el('big'))),
  },
  {
    name: 'cascade/combinators',
    css: `.i { height: 10px } .a + .i { width: 50px } .a ~ .c { width: 70px } .p > .i { margin-left: 5px } .p .deep { width: 20px }`,
    root: el('root', el('p', el('i a'), el('i'), el('i c'), el('w', el('i deep')))),
  },
  {
    name: 'cascade/layer-order',
    css: `@layer base, theme;
          @layer theme { .a { width: 80px } }
          @layer base { .a { width: 40px; height: 10px } .b.b { width: 200px; height: 10px } }
          .b { width: 120px }`,
    root: el('root', el('a'), el('b')),
    notes: 'theme beats base though declared earlier; the unlayered .b beats the more specific layered .b.b.',
  },
  {
    name: 'cascade/layer-important-reversal',
    css: `@layer base, theme;
          @layer base { .a { width: 40px !important; height: 10px } }
          @layer theme { .a { width: 80px !important } }
          .a { width: 160px !important }`,
    root: el('root', el('a')),
    notes: 'For !important the layer order reverses: base wins over theme and over unlayered.',
  },
  {
    name: 'cascade/important',
    css: `.a { width: 50px !important; height: 10px } .a.b { width: 100px } .c { height: 10px !important } .c.c.c { height: 40px }`,
    root: el('root', el('a b'), el('c')),
  },
  {
    name: 'cascade/where-zero-specificity',
    css: `:where(.box .a) { width: 100px; height: 30px } .a { width: 50px } :where(.box) .b { width: 60px; height: 10px } .b { width: 20px }`,
    root: el('root', el('box', el('a'), el('b'))),
  },
  {
    name: 'cascade/is-specificity',
    css: `:is(.box, .x.y.z) .a { width: 100px; height: 10px } .box .a.a { width: 50px }`,
    root: el('root', el('box', el('a'))),
    notes: ':is() takes its most specific argument: (0,3,0) + .a = (0,4,0) beats .box .a.a (0,3,0), so 100px.',
  },
  {
    name: 'cascade/inherit-initial-keywords',
    css: `.p { width: 150px; height: 40px; padding: 5px; box-sizing: border-box } .a { width: inherit; height: 10px }
          .c { width: 30px } .c.d { width: initial; height: 10px }`,
    root: el('root', el('p', el('a'), el('c d'))),
    notes: '.a inherits 150px (wider than the 140px it would fill); initial puts width back to auto.',
  },
  {
    name: 'cascade/inherit-box-longhands',
    css: `.p { width: 150px; padding: 5px; margin: 0 0 0 7px } .a { padding-left: inherit; padding-top: inherit; height: 10px }
          .b { margin-left: inherit; height: 10px } .c { margin: inherit; height: 10px }`,
    root: el('root', el('p', el('a'), el('b'), el('c'))),
  },
  {
    name: 'cascade/media-query',
    css: `.a { width: 10px; height: 10px } @media (min-width: 300px) { .a { width: 100px } } @media (max-width: 299px) { .a { width: 200px } }`,
    root: el('root', el('a')),
  },
  {
    name: 'cascade/inherit-grid-placement',
    css: `.g { display: grid; grid-template-columns: [a] 50px [b] 60px [c]; grid-auto-rows: 20px; justify-items: end; width: 110px }
          .p { display: grid; grid-column: a / c; grid-template-columns: inherit; grid-auto-rows: inherit; justify-items: inherit }
          .k { grid-column: b; width: 10px; height: 5px } .m { grid-column: inherit; width: 20px; height: 5px }`,
    root: el('root', el('g', el('p', el('k'), el('m')))),
    notes: '.p takes the template with its line names, the auto rows and justify-items; .m takes .p\'s placement (a / c) in .p.',
  },
  {
    name: 'cascade/order-inherit',
    css: `.r { display: flex; width: 300px } .i { width: 40px; height: 10px } .w { display: flex; order: -1 } .w > .x { order: inherit }`,
    root: el('root', el('r', el('i'), el('w', el('i'), el('i x')))),
    notes: '.w goes first in .r; .x inherits -1 and goes first in .w.',
  },
  {
    name: 'cascade/revert-layer',
    css: `@layer base, top;
          @layer base { .a { width: 80px; height: 10px } }
          @layer top { .a { width: 120px } .a.b { width: revert-layer } }
          .c { width: 50px; height: 10px } .c.d { width: revert-layer }
          @layer base { .e { width: 30px !important; height: 10px } .e.f { width: revert-layer !important } } @layer top { .e { width: 60px !important } }
          .g { width: 20px; height: 10px } .g.h { width: revert-layer !important } @layer base { .g { width: 40px } }`,
    root: el('root', el('a b'), el('c d'), el('e f'), el('g h')),
    notes: '.a.b rolls back to the base layer (80); .c.d, unlayered, to the layers, which say nothing (auto). Chrome rolls back past the declaration\'s own layer and every later one, normal or important: .e.f in base drops top\'s important 60 too (auto), .g.h drops the unlayered 20 (40).',
  },
  {
    name: 'cascade/revert-and-unset',
    css: `.p { width: 120px; padding-left: 6px } .a { width: 40px; height: 10px } .a.r { width: revert } .a.u { width: unset }
          .k { padding-left: inherit; height: 10px } .k.u { padding-left: unset }`,
    root: el('root', el('p', el('a r'), el('a u'), el('k'), el('k u'))),
    notes: 'revert in the author origin goes back to the UA stylesheet (a div: auto width); unset on a non-inherited property is initial.',
  },
  {
    name: 'cascade/custom-property-important',
    css: `.k { width: var(--w); height: 10px } .a { --w: 10px !important } .a.b { --w: 20px }
          .c { --w: 30px !important; --w: 40px } .p { --w: 50px !important } .p > .q { --w: 60px }`,
    root: el('root', el('k a b'), el('k c'), el('p', el('k q'))),
    notes:
      'An important custom property beats a more specific normal one (10) and a later normal one in its own rule (30); ' +
      'importance does not reach the children: .q declares its own (60).',
  },
  {
    name: 'cascade/custom-property-important-layers',
    css: `@layer one, two; .k { width: var(--w); height: 10px }
          @layer one { .l { --w: 30px !important } } @layer two { .l { --w: 40px !important } } .l { --w: 50px }
          @layer one { .r { --w: 60px } } @layer two { .r { --w: revert-layer !important } } .r { --w: 70px }`,
    root: el('root', el('k l'), el('k r')),
    notes: 'Among important declarations the earlier layer wins (30); revert-layer !important in two rolls back to one (60).',
  },
  {
    name: 'cascade/registered-initial-value',
    css: `@property --w { syntax: '<length>'; inherits: true; initial-value: 40px }
          @property --h { syntax: '<length>'; inherits: false; initial-value: 15px }
          .k { width: var(--w); height: var(--h) } .p { --w: 60px; --h: 30px }`,
    root: el('root', el('k'), el('p k', el('k'))),
    notes: 'A registered property nothing declares has its initial value (40, 15); the inheriting one passes 60 down, the other is 15 again below .p.',
  },
  {
    name: 'cascade/role-name-declared-by-author',
    css: `.root { --accent: 40px; --background: 15px } .k { width: var(--accent); height: var(--background) }
          .card { --accent: 80px }`,
    root: el('root', el('k'), el('card', el('k')), el('k')),
    notes:
      'A platform role is declared by the platform at the root, as a user agent would; an author may declare its name, and the ' +
      'cascade decides as for any custom property. Modelled here with the root rule first: .card replaces --accent only inside ' +
      'it (80; 40 before and after it), the root\'s --background reaches every box (15).',
  },
]

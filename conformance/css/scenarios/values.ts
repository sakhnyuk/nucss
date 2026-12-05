// Values and box properties that decide layout: calc() / min() / max() / clamp() with % and px, var() with fallback
// and inheritance, em / rem / vw / vh, aspect-ratio, display: none, overflow: hidden.
import { el, many, text, type CssScenario } from '../types'

export const values: CssScenario[] = [
  {
    name: 'calc/px-and-percent',
    css: `.box { width: 300px } .a { width: calc(50% - 20px); margin-left: calc(10px + 5%); height: 10px }
          .b { width: calc(100% / 3); height: calc(10px * 2) }`,
    root: el('root', el('box', el('a'), el('b'))),
  },
  {
    name: 'calc/nested',
    css: `.box { width: 320px } .a { width: calc((100% - 2 * 10px) / 3); height: calc(1px + 2px * 7) }`,
    root: el('root', el('box', el('a'))),
  },
  {
    name: 'calc/nested-number-arithmetic',
    css: `.a { width: 50px; height: calc(1px + (2px * (3 + 4))) }`,
    root: el('root', el('a')),
  },
  {
    name: 'calc/min-max-clamp',
    css: `.box { width: 300px } .a { width: min(50%, 120px); height: 10px } .b { width: max(50%, 120px); height: 10px }
          .c { width: clamp(100px, 20%, 300px); height: 10px } .d { width: clamp(10px, 80%, 200px); height: 10px }`,
    root: el('root', el('box', el('a'), el('b'), el('c'), el('d'))),
  },
  {
    name: 'calc/padding-margin',
    css: `.box { width: 200px } .a { padding: calc(5% + 2px); margin-top: max(10px, 10%); height: 10px }`,
    root: el('root', el('box', el('a'))),
  },
  {
    name: 'calc/grid-track-in-minmax',
    css: `.g { display: grid; grid-template-columns: 100px minmax(calc(10px + 10%), 60px) 1fr; width: 300px; grid-auto-rows: 10px }`,
    root: el('root', el('g', ...many(3, 'i'))),
  },
  {
    name: 'calc/grid-track',
    css: `.g { display: grid; grid-template-columns: calc(50% - 5px) 1fr minmax(calc(10px + 10%), 60px); width: 300px; grid-auto-rows: 10px }`,
    root: el('root', el('g', ...many(3, 'i'))),
  },
  {
    name: 'calc/grid-track-rows-and-clamp',
    css: `.g { display: grid; width: 300px; height: 200px; grid-template-columns: clamp(50px, 10%, 80px) calc(10% - 100px) 1fr;
          grid-template-rows: clamp(10px, 10%, 40px) calc(100% / (2 + 2)) max(5px, 5%) }`,
    root: el('root', el('g', ...many(9, 'i'))),
  },
  {
    name: 'calc/grid-track-auto-fill',
    css: `.g { display: grid; width: 300px; grid-template-columns: repeat(auto-fill, calc(20% + 10px)); grid-auto-rows: max(10px, 2px * 3); gap: 2px }`,
    root: el('root', el('g', ...many(6, 'i'))),
  },
  {
    name: 'calc/grid-track-fit-content',
    css: `.g { display: grid; width: 300px; grid-template-columns: fit-content(calc(10% + 20px)) 1fr; grid-auto-rows: 40px }
          .w { display: flex; flex-wrap: wrap } .b { width: 40px; height: 10px; flex: none }`,
    root: el('root', el('g', el('w', el('b'), el('b')), el('i'))),
  },
  {
    name: 'calc/number-terms',
    css: `.box { width: 300px } .a { width: calc(100% / (2 + 1)); height: calc((3 + 4) * 2px) }
          .b { width: calc(min(2, 3) * 25px); height: calc(30px / calc(4 / 2)) } .c { width: calc(5px * clamp(1, 7, (2 * 2))); height: 3px }`,
    root: el('root', el('box', el('a'), el('b'), el('c'))),
  },
  {
    name: 'calc/flex-basis',
    css: `.r { display: flex; width: 300px; height: 20px } .a { flex: 0 0 calc(25% + 10px) } .b { flex: 1 1 calc(10% - 5px) }`,
    root: el('root', el('r', el('a'), el('b'))),
  },
  {
    name: 'calc/inset',
    css: `.p { position: relative; width: 200px; height: 100px } .a { position: absolute; left: calc(50% - 15px); top: calc(100% - 30px); width: 30px; height: 30px }`,
    root: el('root', el('p', el('a'))),
  },
  {
    name: 'var/basic',
    css: `.root { --w: 120px; --h: 30px } .a { width: var(--w); height: var(--h) }`,
    root: el('root', el('a')),
  },
  {
    name: 'var/fallback',
    css: `.a { width: var(--missing, 80px); height: 10px } .b { width: var(--nope, var(--also-nope, 33px)); height: 10px }
          .c { --set: 50px; width: var(--set, 10px); height: 10px }`,
    root: el('root', el('a'), el('b'), el('c')),
  },
  {
    name: 'var/inheritance',
    css: `.root { --gap: 10px; --size: 40px } .mid { --size: 60px } .i { width: var(--size); height: 10px; margin-top: var(--gap) }`,
    root: el('root', el('i'), el('mid', el('i'), el('deep', el('i')))),
  },
  {
    name: 'var/in-calc',
    css: `.root { --n: 3; --unit: 8px } .a { width: calc(var(--n) * var(--unit) * 5); height: calc(var(--unit) + 2px) }`,
    root: el('root', el('a')),
  },
  {
    name: 'var/invalid-at-computed-time',
    css: `.root { --w: red } .a { width: 70px } .a { width: var(--w); height: 10px }`,
    root: el('root', el('a')),
    notes: 'An invalid substituted value makes width unset (auto: full width), not the earlier 70px.',
  },
  {
    name: 'var/grid-template',
    css: `.root { --cols: 60px 1fr 60px } .g { display: grid; grid-template-columns: var(--cols); grid-auto-rows: 10px }`,
    root: el('root', el('g', ...many(3, 'i'))),
  },
  {
    name: 'units/em',
    css: `.p { font-size: 20px } .a { width: 5em; padding: 0.5em; height: 1em } .q { font-size: 1.5em } .b { width: 2em; height: 2em }`,
    root: el('root', el('p', el('a'), el('q', el('b')))),
  },
  {
    name: 'units/em-font-size-percent',
    css: `.p { font-size: 10px } .q { font-size: 150% } .r { font-size: 2em } .b { width: 10em; height: 1em }`,
    root: el('root', el('p', el('q', el('r', el('b'))))),
  },
  {
    name: 'units/rem',
    css: `.p { font-size: 30px } .a { width: 10rem; height: 1rem; margin-left: 0.5rem }`,
    root: el('root', el('p', el('a'))),
  },
  {
    name: 'units/vw-vh',
    css: `.a { width: 50vw; height: 10vh } .b { width: calc(100vw - 40px); height: 5vh; margin-left: 2vw }`,
    root: el('root', el('a'), el('b')),
  },
  {
    name: 'aspect-ratio/block',
    css: `.a { width: 100px; aspect-ratio: 16 / 9 } .b { height: 50px; width: 40px; aspect-ratio: 2 } .c { width: 50%; aspect-ratio: 1 }
          .d { aspect-ratio: 4 / 1 }`,
    root: el('root', el('a'), el('b'), el('c'), el('d')),
    notes: '.b has both sizes: the ratio is ignored. .d: auto width fills, height follows the ratio.',
  },
  {
    name: 'aspect-ratio/min-height-and-padding',
    css: `.a { width: 100px; aspect-ratio: 2; min-height: 80px } .b { width: 100px; aspect-ratio: 1; padding: 10px }
          .c { width: 100px; aspect-ratio: 1; padding: 10px; box-sizing: border-box }`,
    root: el('root', el('a'), el('b'), el('c')),
  },
  {
    name: 'aspect-ratio/min-height-container',
    css: `.a { width: 100px; aspect-ratio: 2; min-height: 80px } .k { height: 10px }`,
    root: el('root', el('a', el('k'))),
    notes: 'As aspect-ratio/min-height-and-padding .a, but a block container rather than a leaf.',
  },
  {
    name: 'aspect-ratio/max-height-definite-width',
    css: `.a { width: 100px; aspect-ratio: 2; max-height: 30px } .b { width: 60px; aspect-ratio: 2; max-height: 20px }
          .c { height: 50px; aspect-ratio: 2; min-width: 200px } .d { height: 50px; aspect-ratio: 2; max-width: 40px }`,
    root: el('root', el('a'), el('b'), el('c'), el('d')),
    notes: 'A definite size keeps its value; the other axis takes its own limits only (CSS Sizing 4 §5.1).',
  },
  {
    name: 'aspect-ratio/flex-items-definite-size',
    css: `.r { display: flex; flex-wrap: wrap; width: 400px; align-items: flex-start } .r > * { flex-shrink: 0 }
          .a { width: 100px; aspect-ratio: 2; min-height: 80px } .b { width: 100px; aspect-ratio: 2; max-height: 30px }
          .c { height: 100px; aspect-ratio: 1; max-width: 80px } .d { height: 50px; aspect-ratio: 2; min-width: 150px }`,
    root: el('root', el('r', el('a'), el('b'), el('c'), el('d'))),
  },
  {
    name: 'aspect-ratio/grid-item-definite-width',
    css: `.g { display: grid; grid-template-columns: 300px; align-items: start; justify-items: start }
          .a { width: 100px; aspect-ratio: 2; min-height: 80px } .b { width: 100px; aspect-ratio: 2; max-height: 30px }`,
    root: el('root', el('g', el('a'), el('b'))),
  },
  {
    name: 'aspect-ratio/grid-item',
    css: `.g { display: grid; grid-template-columns: 100px 150px; align-items: start } .i { aspect-ratio: 1 }`,
    root: el('root', el('g', el('i'), el('i'))),
  },
  {
    name: 'display-none/block',
    css: `.a { height: 20px } .gone { display: none; height: 50px }`,
    root: el('root', el('a'), el('gone', el('a')), el('a')),
  },
  {
    name: 'display-none/flex-and-grid',
    css: `.r { display: flex; gap: 10px; width: 300px; height: 20px } .i { flex: 1 } .gone { display: none }
          .g { display: grid; grid-template-columns: repeat(3, 50px); grid-auto-rows: 10px }`,
    root: el('root', el('r', el('i'), el('i gone'), el('i')), el('g', el('i'), el('i gone'), el('i'), el('i'))),
  },
  {
    name: 'overflow-hidden/bfc-stops-margin-collapse',
    css: `.first { height: 10px } .outer { margin-top: 10px; overflow: hidden } .inner { margin-top: 25px; height: 20px }`,
    root: el('root', el('first'), el('outer', el('inner'))),
  },
  {
    name: 'overflow-hidden/flex-item-min-size',
    css: `.r { display: flex; width: 100px; height: 20px } .a { flex: 1; overflow: hidden } .w { width: 150px } .b { width: 50px; flex-shrink: 0 }`,
    root: el('root', el('r', el('a', el('w')), el('b'))),
    notes: 'overflow other than visible makes min-width: auto resolve to 0.',
  },
  {
    name: 'overflow-hidden/flex-item-min-size-visible',
    css: `.r { display: flex; width: 100px; height: 20px } .a { flex: 1 } .w { width: 150px } .b { width: 50px; flex-shrink: 0 }`,
    root: el('root', el('r', el('a', el('w')), el('b'))),
  },
  {
    name: 'overflow-hidden/text-clipped-height',
    css: `.a { height: 30px; overflow: hidden; width: 60px } .b { height: 10px }`,
    root: el('root', text('a', 6), el('b')),
  },
]

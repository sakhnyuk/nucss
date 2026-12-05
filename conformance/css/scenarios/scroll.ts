// Scroll containers: the package's ScrollView (a scroll view and its anonymous content node in the engine, an
// `overflow` box in Chrome). Frames of the children are relative to the scroll view, not scrolled.
import { el, many, scroll, text, type CssScenario } from '../types'

const ua = 'overflow: auto;' // what a ScrollView has by default in the engine

export const scrollScenarios: CssScenario[] = [
  {
    name: 'scroll/column-items-shrink',
    css: `.s { ${ua} height: 100px; display: flex; flex-direction: column; gap: 10px; padding: 8px }
          .c { height: 40px }`,
    root: el('root', scroll('s', ...many(5, 'c'))),
    notes: 'Flex items shrink to fit a scroll container as any other (flex-shrink: 1, min-height: auto is 0 here).',
  },
  {
    name: 'scroll/column-gap-padding',
    css: `.s { ${ua} height: 100px; display: flex; flex-direction: column; gap: 10px; padding: 8px }
          .c { height: 40px; flex-shrink: 0 }`,
    root: el('root', scroll('s', ...many(5, 'c'))),
  },
  {
    name: 'scroll/block-flow',
    css: `.s { ${ua} height: 120px; padding: 10px 20px } .c { height: 50px; margin-bottom: 10px }`,
    root: el('root', scroll('s', ...many(4, 'c'))),
  },
  {
    name: 'scroll/short-content-justify-center',
    css: `.s { ${ua} height: 100px; display: flex; flex-direction: column; justify-content: center } .c { height: 20px }`,
    root: el('root', scroll('s', el('c'))),
  },
  {
    name: 'scroll/percent-height-child',
    css: `.s { ${ua} height: 100px } .c { height: 50% } .d { height: 200px }`,
    root: el('root', scroll('s', el('c'), el('d'))),
  },
  {
    name: 'scroll/horizontal-row',
    css: `.s { overflow-x: auto; overflow-y: hidden; height: 60px; display: flex; gap: 10px } .c { width: 180px; flex-shrink: 0 }`,
    root: el('root', scroll('s', ...many(4, 'c'))),
  },
  {
    name: 'scroll/grid-of-cards',
    css: `.s { ${ua} height: 150px; display: grid; grid-template-columns: repeat(3, 1fr); gap: 8px; padding: 4px }
          .c { height: 60px }`,
    root: el('root', scroll('s', ...many(10, 'c'))),
  },
  {
    name: 'scroll/flex-item-in-column',
    css: `.root { display: flex; flex-direction: column } .top { height: 50px } .s { ${ua} flex: 1 }
          .c { height: 120px }`,
    root: el('root', el('top'), scroll('s', ...many(4, 'c')), el('top')),
  },
  {
    name: 'scroll/border-and-text',
    css: `.s { ${ua} height: 80px; border: 3px solid; padding: 5px } .t { margin-bottom: 4px }`,
    root: el('root', scroll('s', text('t', 12), text('t', 30))),
  },
  {
    name: 'scroll/no-height-grows-with-content',
    css: `.s { ${ua} padding: 6px } .c { height: 30px }`,
    root: el('root', scroll('s', ...many(3, 'c'))),
  },
  {
    name: 'scroll/child-wider-than-scroller',
    css: `.s { ${ua} height: 100px; padding: 10px } .c { width: 700px; height: 40px } .d { height: 40px }`,
    root: el('root', scroll('s', el('c'), el('d'))),
  },
  {
    name: 'scroll/nested',
    css: `.s { ${ua} height: 200px; padding: 5px } .h { overflow-x: auto; overflow-y: hidden; height: 80px; display: flex; gap: 6px }
          .i { width: 150px; flex-shrink: 0 } .c { height: 100px; margin-top: 10px }`,
    root: el('root', scroll('s', scroll('h', ...many(5, 'i')), ...many(3, 'c'))),
  },
  {
    name: 'scroll/flex-last-margin',
    css: `.s { ${ua} height: 100px; display: flex; flex-direction: column; padding-bottom: 7px } .c { height: 40px; margin-bottom: 12px }`,
    root: el('root', scroll('s', ...many(3, 'c'))),
  },
  {
    name: 'scroll/in-nested-flex-grows-the-parent',
    css: `.root { display: flex; flex-direction: column } .g { flex: 1; display: flex; flex-direction: column }
          .t { height: 50px } .s { ${ua} flex: 1 } .c { height: 200px; flex-shrink: 0 }`,
    root: el('root', el('g', el('t'), scroll('s', ...many(3, 'c')))),
    notes: 'The intermediate flex item has min-height: auto, so it grows to its content and nothing scrolls.',
  },
  {
    name: 'scroll/in-nested-flex-min-height-0',
    css: `.root { display: flex; flex-direction: column } .g { flex: 1; min-height: 0; display: flex; flex-direction: column }
          .t { height: 50px } .s { ${ua} flex: 1 } .c { height: 200px; flex-shrink: 0 }`,
    root: el('root', el('g', el('t'), scroll('s', ...many(3, 'c')))),
  },
  {
    name: 'scroll/hidden-axis-with-overflow',
    css: `.s { overflow-x: hidden; overflow-y: auto; width: 200px; height: 100px; padding: 5px; border: 2px solid }
          .t { overflow-x: auto; overflow-y: hidden; width: 200px; height: 100px }
          .c { width: 700px; height: 300px }`,
    root: el('root', { ...scroll('s', el('c')), id: 's' }, { ...scroll('t', el('c')), id: 't' }),
    frameDepartures: [
      { id: 's:scroll', engine: [2, 2, 210, 310], departs: 'the content of a ScrollView takes no overflow along a hidden axis (nothing pans there); Chrome\'s scrollWidth counts it' },
      { id: 't:scroll', engine: [0, 0, 700, 100], departs: 'the same along y' },
    ],
    notes:
      'An axis whose overflow is hidden can be scrolled by a script in a browser, so scrollWidth / scrollHeight count its ' +
      'overflow. A native scroll view pans wherever its content is larger than itself, so here the content is as large as ' +
      'the scrollport along such an axis (docs/SCROLL.md).',
  },
  {
    name: 'scroll/block-last-margin',
    css: `.s { ${ua} width: 200px; height: 200px; padding-bottom: 8px } .c { width: 50px; height: 50px; margin-top: 150px }
          .m { margin-bottom: 150px } .n { margin-bottom: -100px }`,
    root: el('root', scroll('s', el('c m')), scroll('s', el('c n'))),
    notes:
      'A block scroll container keeps its last child\'s bottom margin and adds its padding after it: 150 + 50 + 150 + 8 = 358 ' +
      '(Taffy patch 0007); with a negative margin the content ends inside the client box (208).',
  },
]

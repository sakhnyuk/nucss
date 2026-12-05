// `display: contents`: the box is gone and its children are laid out as its parent's (CSS Display 3 §2.5); selectors
// and inheritance still see it. Frames are relative to the parent element (Chrome reports a contents box as having no
// box: [0 0 0 0]; the engine's view of it spans its parent's box, compared here by its children only).
import { el, text, type CNode, type CssScenario } from '../types'

/** Chrome has no box for a `contents` element: its frame is left out of the comparison by giving it none to compare. */
const contents = (cls: string, ...children: CNode[]): CNode => ({ cls, children, noFrame: true })

export const contentsScenarios: CssScenario[] = [
  {
    name: 'contents/children-are-flex-items',
    css: `.root { display: flex; gap: 10px; align-items: flex-start } .c { display: contents } .i { width: 50px; height: 40px }
          .grow { flex: 1; height: 20px }`,
    root: el('root', el('i'), contents('c', el('i'), el('grow')), el('i')),
  },
  {
    name: 'contents/children-are-grid-items',
    css: `.root { display: grid; grid-template-columns: 100px 100px 100px; gap: 5px } .c { display: contents } .i { height: 30px }`,
    root: el('root', el('i'), contents('c', el('i'), el('i'), el('i')), el('i')),
  },
  {
    name: 'contents/in-block-flow-margins-collapse',
    css: `.c { display: contents; margin: 40px; padding: 30px } .i { height: 20px; margin: 10px 0 }`,
    root: el('root', el('i'), contents('c', el('i'), el('i'))),
    notes: "Its own margin and padding apply to nothing; its children's margins collapse with their new siblings'.",
  },
  {
    name: 'contents/nested',
    css: `.root { display: flex; flex-direction: column } .c { display: contents } .i { height: 25px; width: 60px }`,
    root: el('root', contents('c', el('i'), contents('c', el('i'), el('i'))), el('i')),
  },
  {
    name: 'contents/absolute-child-uses-the-grandparent-as-containing-block',
    css: `.p { position: relative; width: 300px; height: 200px; padding: 10px } .c { display: contents; position: relative }
          .a { position: absolute; right: 0; bottom: 0; width: 40px; height: 30px }`,
    root: el('root', el('p', contents('c', el('a')))),
    notes: 'A contents box is no containing block: `position` on it applies to no box.',
  },
  {
    name: 'contents/percent-of-the-grandparent',
    css: `.p { width: 400px } .c { display: contents; width: 100px } .i { width: 50%; height: 10px }`,
    root: el('root', el('p', contents('c', el('i')))),
  },
  {
    name: 'contents/inherits-and-selects-as-before',
    css: `.root { display: flex } .c { display: contents; --w: 70px } .c > .i { width: var(--w); height: 20px }
          .i:nth-child(2) { height: 40px }`,
    root: el('root', contents('c', el('i'), el('i'))),
  },
  {
    name: 'contents/text-leaf-inside',
    css: `.root { display: flex; align-items: flex-start; width: 200px } .c { display: contents } .t { flex: 1 }`,
    root: el('root', contents('c', text('t', 3)), el('t')),
  },
  {
    name: 'contents/inside-an-offset-parent',
    css: `.p { margin: 30px 0 0 40px; padding: 7px; border: 3px solid; display: flex; gap: 4px; width: 300px }
          .c { display: contents } .i { width: 30px; height: 30px }`,
    root: el('root', el('p', el('i'), contents('c', el('i'), contents('c', el('i'))))),
  },
  {
    name: 'contents/a-press-goes-through-it',
    css: `.root { position: relative } .under { width: 200px; height: 200px }
          .over { position: absolute; inset: 0 } .c { display: contents } .i { width: 50px; height: 50px }`,
    root: el('root', el('under'), el('over', contents('c', el('i')))),
    hits: [{ at: [25, 25] }, { at: [150, 150] }],
    notes: 'The contents box takes no press; its child does; the absolute box under it still does.',
  },
]

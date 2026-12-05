// Positioning: relative offsets, absolute boxes with insets, the containing block (nearest positioned ancestor,
// padding box), percentage insets, static position, auto margins.
import { el, type CssScenario } from '../types'

export const position: CssScenario[] = [
  {
    name: 'position/relative-offsets',
    css: `.a { position: relative; top: 10px; left: 20px; height: 20px; width: 50px }
          .b { position: relative; right: 15px; bottom: 5px; height: 20px; width: 50px } .c { height: 20px }`,
    root: el('root', el('a'), el('b'), el('c')),
  },
  {
    name: 'position/relative-percent',
    css: `.box { width: 200px; height: 100px } .a { position: relative; left: 10%; top: 10%; height: 20px }`,
    root: el('root', el('box', el('a'))),
    notes: 'left: 10% of the containing block width (20px), top: 10% of its definite height (10px).',
  },
  {
    name: 'position/absolute-insets',
    css: `.p { position: relative; width: 300px; height: 200px } .a { position: absolute; top: 10px; left: 20px; right: 30px; bottom: 40px }`,
    root: el('root', el('p', el('a'))),
  },
  {
    name: 'position/absolute-size-right-bottom',
    css: `.p { position: relative; width: 300px; height: 200px } .a { position: absolute; right: 10px; bottom: 20px; width: 50px; height: 30px }`,
    root: el('root', el('p', el('a'))),
  },
  {
    name: 'position/absolute-percent-insets',
    css: `.p { position: relative; width: 300px; height: 200px } .a { position: absolute; top: 10%; left: 25%; width: 50%; height: 20% }`,
    root: el('root', el('p', el('a'))),
  },
  {
    name: 'position/absolute-in-static-parent',
    css: `.gp { position: relative; width: 300px; height: 200px; padding: 10px } .s { margin: 20px; height: 50px }
          .a { position: absolute; top: 5px; left: 5px; width: 30px; height: 30px }`,
    root: el('root', el('gp', el('s', el('a')))),
    notes: 'The containing block is the positioned grandparent; the frame is still reported relative to the parent.',
  },
  {
    name: 'position/absolute-padding-box',
    css: `.p { position: relative; width: 200px; height: 100px; border: 5px solid; padding: 20px }
          .a { position: absolute; top: 0; left: 0; width: 10px; height: 10px }
          .b { position: absolute; right: 0; bottom: 0; width: 10px; height: 10px }
          .c { position: absolute; top: 0; left: 0; right: 0; bottom: 0 }`,
    root: el('root', el('p', el('a'), el('b'), el('c'))),
  },
  {
    name: 'position/absolute-static-position-block',
    css: `.p { position: relative; width: 200px; padding: 10px } .x { height: 30px } .a { position: absolute; width: 20px; height: 20px }
          .y { height: 10px }`,
    root: el('root', el('p', el('x'), el('a'), el('y'))),
    notes: 'No insets: the box sits where it would have been in flow (after .x).',
  },
  {
    name: 'position/absolute-static-position-flex',
    css: `.p { position: relative; display: flex; justify-content: center; align-items: center; width: 200px; height: 100px }
          .a { position: absolute; width: 20px; height: 20px } .b { width: 50px; height: 50px }`,
    root: el('root', el('p', el('a'), el('b'))),
    notes: 'The static position of an absolute child of a flex container follows justify-content and align-items.',
  },
  {
    name: 'position/absolute-auto-margins-center',
    css: `.p { position: relative; width: 300px; height: 200px }
          .a { position: absolute; left: 0; right: 0; top: 0; bottom: 0; width: 100px; height: 50px; margin: auto }`,
    root: el('root', el('p', el('a'))),
  },
  {
    name: 'position/absolute-shrink-to-fit',
    css: `.p { position: relative; width: 300px; height: 200px } .a { position: absolute; top: 0; left: 10px; padding: 5px }
          .c { width: 70px; height: 10px }`,
    root: el('root', el('p', el('a', el('c')))),
  },
  {
    name: 'position/absolute-nested-relative',
    css: `.outer { position: relative; width: 300px; height: 200px } .mid { margin-left: 40px; position: relative; top: 10px; height: 100px }
          .a { position: absolute; bottom: 0; right: 0; width: 25%; height: 50% }`,
    root: el('root', el('outer', el('mid', el('a')))),
  },
  // `position: fixed`: out of flow, against the viewport (the layout root), whatever its ancestors are; the frame is
  // still reported relative to the parent.
  {
    name: 'position/fixed-against-the-viewport',
    css: `.wrap { position: relative; margin: 40px; width: 200px; height: 100px }
          .f { position: fixed; top: 10px; right: 20px; width: 50px; height: 30px }`,
    root: el('root', el('wrap', el('f'))),
  },
  {
    name: 'position/fixed-inset-0',
    css: `.wrap { margin: 30px; padding: 10px; width: 100px; height: 50px } .f { position: fixed; inset: 0 }`,
    root: el('root', el('wrap', el('wrap', el('f')))),
  },
  {
    name: 'position/fixed-percent-of-the-viewport',
    css: `.wrap { position: relative; width: 100px; height: 100px } .f { position: fixed; left: 10%; bottom: 10%; width: 50%; height: 20% }`,
    root: el('root', el('wrap', el('f'))),
  },
  {
    name: 'position/fixed-static-position',
    css: `.wrap { margin: 20px; padding: 10px; width: 200px } .x { height: 30px } .f { position: fixed; width: 20px; height: 20px }
          .y { height: 10px }`,
    root: el('root', el('wrap', el('x'), el('f'), el('y'))),
    notes: 'No insets: where it would have been in flow, as an absolute box.',
  },
  {
    name: 'position/fixed-contains-absolute',
    css: `.f { position: fixed; top: 20px; left: 30px; width: 100px; height: 80px }
          .a { position: absolute; right: 0; bottom: 0; width: 10px; height: 10px }`,
    root: el('root', el('f', el('a'))),
  },
  {
    name: 'position/fixed-takes-no-room',
    css: `.root { display: flex } .f { position: fixed; top: 0; left: 0; width: 50px; height: 50px } .i { width: 100px; height: 40px }`,
    root: el('root', el('i'), el('f'), el('i')),
  },
  // A `transform`, a `filter`, a `perspective`: the containing block of out-of-flow descendants, `fixed`
  // ones too, whatever its `position` (CSS Position 3 §2.1).
  {
    name: 'position/fixed-inside-a-transformed-ancestor',
    css: `.t { margin: 50px 0 0 60px; width: 200px; height: 100px; transform: translateX(0) }
          .f { position: fixed; top: 10px; right: 10px; width: 20px; height: 20px }`,
    root: el('root', el('t', el('f'))),
  },
  {
    name: 'position/fixed-inside-a-filtered-ancestor',
    css: `.t { margin: 30px; width: 150px; height: 80px; filter: opacity(1) } .f { position: fixed; inset: 0 }`,
    root: el('root', el('t', el('f'))),
  },
  {
    name: 'position/fixed-inside-a-container-is-not-contained',
    css: `.t { margin: 20px; width: 220px; height: 90px; container-type: inline-size } .f { position: fixed; bottom: 0; left: 0; width: 10px; height: 10px }`,
    root: el('root', el('t', el('f'))),
    notes: '`container-type` is size and style containment, not layout containment: the viewport stays the containing block.',
  },
  {
    name: 'position/absolute-inside-a-transformed-static-box',
    css: `.gp { position: relative; padding: 20px; width: 300px; height: 200px } .t { margin: 10px; width: 100px; height: 100px; rotate: 0deg }
          .a { position: absolute; right: 0; bottom: 0; width: 10px; height: 10px }`,
    root: el('root', el('gp', el('t', el('a')))),
  },
  {
    name: 'position/a-transform-none-contains-nothing',
    css: `.t { margin: 40px; width: 100px; height: 100px; transform: none; filter: none } .f { position: fixed; top: 0; left: 0; width: 10px; height: 10px }`,
    root: el('root', el('t', el('f'))),
  },
]

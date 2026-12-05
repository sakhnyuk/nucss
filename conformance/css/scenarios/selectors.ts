// Attribute selectors and the states of form controls, against Chrome: each rule gives the nodes it matches a size
// of its own, so which rules match shows in the frames. Attributes are set on the element in Chrome and through
// `nuc_node_set_attribute` in the engine; `tag: 'button'` is a `View` given `disabled` (a control), `tag: 'input'`
// a `TextInput`. `button` / `input` type selectors select nothing in the engine (a warning): the controls' look is
// reset on their class.
import { el, type CNode, type CssScenario } from '../types'

const a = (cls: string, attrs: Record<string, string>, ...children: CNode[]): CNode => ({ cls, attrs, children })
const control = (cls: string, tag: 'button' | 'input', props: Partial<CNode> = {}): CNode => ({ cls, tag, ...props })

/** The UA look of `<button>` and `<input>` taken away, so their boxes are what the CSS says. */
const RESET = `.c { display: block; box-sizing: border-box; border: 0; padding: 0; margin: 0; height: 10px; width: 10px; }`

export const selectors: CssScenario[] = [
  {
    name: 'selectors/attribute-operators',
    css: `.n { height: 10px; width: 10px; }
          .n[data-s] { width: 20px; }
          .n[data-s="open"] { width: 30px; }
          .n[aria-w~=b] { height: 11px; }
          .n[aria-l|=en] { height: 12px; }
          .n[data-p^=pre] { margin-left: 1px; }
          .n[data-p$=post] { margin-left: 2px; }
          .n[data-p*=mid] { margin-left: 3px; }
          .n[data-e=""] { margin-top: 4px; }
          .n[aria-w~=""], .n[data-p^=""], .n[data-p$=""], .n[data-p*=""] { margin-top: 50px; }`,
    root: el(
      'root',
      el('n'),
      a('n', { 'data-s': 'x' }),
      a('n', { 'data-s': 'open' }),
      a('n', { 'data-s': 'Open' }),
      a('n', { 'aria-w': 'a b c' }),
      a('n', { 'aria-w': 'ab' }),
      a('n', { 'aria-l': 'en' }),
      a('n', { 'aria-l': 'en-US' }),
      a('n', { 'aria-l': 'english' }),
      a('n', { 'data-p': 'prefix' }),
      a('n', { 'data-p': 'a-post' }),
      a('n', { 'data-p': 'amidst' }),
      a('n', { 'data-e': '' }),
    ),
  },
  {
    name: 'selectors/attribute-case',
    css: `.n { height: 10px; width: 10px; }
          .n[DATA-S] { width: 20px; }
          .n[data-s=open i] { height: 20px; }
          .n[data-s=open] { margin-top: 5px; }`,
    root: el('root', a('n', { 'data-s': 'open' }), a('n', { 'data-s': 'OPEN' }), a('n', { 'data-s': 'oPeN' })),
    notes: "the `s` flag is left out: Chrome 158 rejects it (CSS.supports('selector([a=b s])') is false); the engine takes it, as Selectors 4 does",
  },
  {
    name: 'selectors/attribute-specificity',
    css: `.n { height: 10px } [data-s] { width: 30px } .n { width: 10px } .n[data-s] { width: 20px } .m.n { width: 40px }`,
    root: el('root', a('n', { 'data-s': '' }), el('n'), a('m n', { 'data-s': '' })),
    notes: 'an attribute selector weighs as a class: [data-s] loses to the later .n, .n[data-s] ties .m.n and loses by order',
  },
  {
    name: 'selectors/attributes-on-other-nodes',
    css: `.x { height: 10px; width: 10px; }
          .u:is(:where(.group)[data-state=open] *) { width: 20px; }
          [data-on] + .x { height: 13px; }
          [data-on] ~ .x { margin-left: 3px; }
          .card:has([aria-invalid=true]) { padding: 4px; }
          .card:has(> [data-on]) > .x { margin-top: 2px; }
          .x:nth-child(2 of [data-on]) { width: 25px; }
          .card:not([data-k]) { margin-left: 7px; }`,
    root: el(
      'root',
      a('group', { 'data-state': 'open' }, el('card', el('x u'), a('x', { 'data-on': '' }), el('x'), a('x', { 'data-on': '' }))),
      el('group', a('card', { 'data-k': '1' }, el('x u'), a('x', { 'aria-invalid': 'true' }))),
    ),
  },
  {
    name: 'selectors/class-attribute',
    css: `.n { height: 10px; width: 10px; }
          [class~=b] { width: 20px; }
          [class^="n a"] { height: 20px; }
          [class$=c] { margin-left: 4px; }
          [class*="a b"] { margin-top: 3px; }
          [class|=n] { padding-left: 2px; }`,
    root: el('root', el('n a b'), el('n b c'), el('n')),
  },
  {
    name: 'selectors/form-states',
    css: `${RESET}
          .c:enabled { width: 20px; }
          .c:disabled { width: 30px; }
          .c:read-write { height: 20px; }
          .c:read-only { margin-left: 5px; }
          .c.auto { height: auto; }
          .c:disabled .k { width: 15px; }
          .k { display: block; height: 4px; width: 4px; }
          .k:enabled, .k:disabled { width: 40px; }`,
    root: el(
      'root c',
      el('c'),
      control('c', 'button'),
      control('c auto', 'button', { disabled: true, children: [el('k')] }),
      control('c', 'input'),
      control('c', 'input', { readOnly: true }),
      control('c', 'input', { disabled: true }),
    ),
    notes: 'a div is neither enabled nor disabled and is read-only; only an editable input is read-write',
  },
  {
    name: 'selectors/reflected-attributes',
    css: `${RESET}
          .c[disabled] { width: 20px; }
          .c[readonly] { height: 20px; }
          .c[inert] { margin-left: 5px; }
          .c:not([disabled]) { margin-top: 1px; }`,
    root: el(
      'root c',
      control('c', 'button', { disabled: true }),
      control('c', 'button'),
      control('c', 'input', { readOnly: true }),
      { cls: 'c', inert: true },
    ),
  },
  {
    name: 'selectors/attributes-no-element-has',
    css: `.n { height: 10px; width: 10px; } .n[type=text] { width: 20px; } .n:not([hidden]) { height: 15px; }`,
    root: el('root', el('n'), a('n', { 'data-type': 'text' })),
    notes: 'warnings in the engine: [type], [hidden]; no element has them, as no div here does in Chrome',
  },
]

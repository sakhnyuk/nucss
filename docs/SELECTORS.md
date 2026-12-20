# Selectors: attributes, form states, restyling

What selectors match beyond classes and element names: attributes and form states, and which elements a change
restyles. Every selector nucss applies is listed in [CSS support](CSS-SUPPORT.md#selectors).

## Attributes

Every component takes `dir`, `role`, `data-*` and `aria-*` props and `inert`, written as on the web:

```tsx
<View className="item" data-state={open ? 'open' : 'closed'} aria-checked={checked} />
```

```css
.item[data-state="open"] { background-color: #eef2ff; }
.item[aria-checked="true"] { font-weight: 600; }
:where(.group)[data-state=open] .label { color: #2563eb; }   /* Tailwind: group-data-[state=open]:… */
```

- **Values** are written as React DOM writes them: a string as it is, a number or a boolean as its text
  (`aria-checked={true}` is `"true"`). `null` and `undefined` remove the attribute.
- **Names** are ASCII lowercase, as in an HTML document: `[DATA-STATE]` is `data-state`. Values compare as written;
  the `i` flag compares them in any ASCII case.
- **Every form** of Selectors 4 works: `[a]`, `=`, `~=`, `|=`, `^=`, `$=`, `*=`, the `i` and `s` flags, escapes,
  `*|a` and `|a`. An attribute selector weighs as a class.
- **Not CSS**, a build error: `[data-n=1]` (quote the value), `[=a]`, a missing value, an unknown flag, a namespace
  prefix (`[svg|a]`).

An element has these attributes:

| Attribute | Value |
|---|---|
| `data-*`, `aria-*`, `role`, `dir` | The element's props |
| `class` | Its classes joined by single spaces, in the author's order. Absent on a view without classes |
| `disabled` | Present on a `View` or `TextInput` whose `disabled` prop is true |
| `readonly` | Present on a read-only `TextInput` |
| `inert` | Present while the `inert` prop is true |

A selector that names any other attribute (`[type]`, `[href]`, `[hidden]`, `[open]`) selects nothing and
gives a warning. `:not([hidden])` then matches everything.

`:dir(ltr)` and `:dir(rtl)` match the element's HTML directionality (inherited from `dir` attributes and
`documentElement.dir`, including `dir="auto"` on `Text` and `TextInput`), as in Selectors 4 — CSS's `direction`
property changes layout and text direction without changing `:dir()`.

Supported `aria-*` attributes and `role` also reach VoiceOver and TalkBack, and `inert` hides the subtree from screen
readers while blocking touches and focus ([accessibility](COMPONENTS.md#accessibility)).

## Form states

| Pseudo-class | Matches | As in Chrome |
|---|---|---|
| `:disabled` | a control whose `disabled` is true | `button[disabled]`, `input[disabled]` |
| `:enabled` | a control that isn't disabled | `button`, `input`, `input[readonly]` |
| `:read-write` | a `TextInput` neither disabled nor read-only | `input`, a `contenteditable` |
| `:read-only` | every other element | `div`, `button`, `input[readonly]`, `input[disabled]` |

A control is a `TextInput`, or a `View` given the `disabled` prop at all, `disabled={false}` included: such a `View`
is the web's `<button>`. A `View` without the prop is a `<div>`, neither `:enabled` nor `:disabled`. `Text`, `Image`
and `ScrollView` take no `disabled`.

- **A disabled `View`** has its own `gestureRecognizers` detached until it is enabled. Its children keep theirs, and
  `:active` still matches it while pressed. Chrome treats a disabled button the same way.
- **A disabled `TextInput`** takes no touches. **A read-only one** (`readOnly`, or React Native's
  `editable={false}`) keeps focus and selection, rejects edits and shows no keyboard, as the web's `readonly`.
- **`:focus-visible`** is `:focus`. Chrome matches it on a text field focused by a tap, and a text field is the only
  focusable element.
- **`:checked` and `:invalid`** select nothing and give a warning in NitroUI (`@nucss/nitro-ui`); write the state as an
  attribute (`[aria-checked="true"]`, `[data-state="checked"]`). In `@nucss/rn` and `@nucss/rn-lite`, `:checked` and
  `:invalid` match React Native control states directly ([interactive states](RN-STYLING.md#interactive-states)).
- **`:indeterminate`, `:valid`, `:required`** and the other validation states select nothing and give a warning. Write
  the state as an attribute: `[aria-checked="mixed"]`, `[data-state="invalid"]`.

## Differences from Chrome

| Selector | nucss | Chrome 158 |
|---|---|---|
| The `s` flag, `[a=b s]` | Taken, as in Selectors 4 and Firefox | An invalid selector: the rule is dropped |
| `[class=…]` | Compares the classes joined by single spaces | Compares the attribute's text |

## What a change restyles

A change of a node's state, class or attribute restyles that node. Elsewhere it restyles only the nodes that can be
the subject of a rule that reads the changed feature, as a browser's invalidation sets do.

| Rule | A change restyles |
|---|---|
| `.group:active .meter` | The `.meter`s below the pressed `.group`. A node that can't match `.group:active` restyles alone |
| `.item:active ~ .item` | The `.item`s after the pressed one |
| `.a:hover + .b .label` | The `.label`s of the next element |
| Tailwind's `group-*` and `peer-*` | The same as the rules above |
| `.card:has(.on) .title` | What the rule reaches from each `.card` whose `:has()` match changed |
| A feature inside `:nth-child(… of S)` | The node's subtree and its siblings' subtrees |

With the bench app's gallery stylesheet, which has such rules, a press on one card of 1,000 (5,336 nodes) restyles
the card alone and takes 11.75 µs in the engine on a Mac (M4 Pro; nuc-bench `cards-example/1000`, "press one card").
With the cards' own stylesheet it takes 5.75 µs (`cards-css/1000`).

## How it is tested

- Attribute selectors and form states are compared with Chrome 158 (`conformance/css/scenarios/selectors.ts`).
- `packages/nitro-ui/test/attributes.test.ts` renders through NitroUI's own host config, so it fails if NitroUI changes
  how props reach a view ([what nucss uses from NitroUI](internals/NITRO-UI.md)).
- `crates/nucss-engine/tests/restyle_counts.rs` counts the restyled nodes for each form of rule.
- `crates/nucss-engine/tests/invalidation.rs` compares the incremental restyle with a tree built afresh, on random
  trees, rules and changes.

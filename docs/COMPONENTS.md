# Components

nucss has five components: `View`, `Text`, `ScrollView`, `Image` and `TextInput`. Each one is NitroUI's component of
the same name with a `className`, and takes NitroUI's props. This page says which component to import, why nucss has
its own, what CSS does to NitroUI's components, and, prop by prop, where a nucss component differs from NitroUI's.

## Which component to import

| You are writing | Import |
|---|---|
| A box, a text, an image, a scroll view or a text field that CSS styles | `View`, `Text`, `Image`, `ScrollView`, `TextInput` from `@nucss/core` |
| A long list with recycled rows, pull to refresh | NitroUI's `List`, with nucss's components as its rows |
| Screens, tabs, split views, headers | `nitro-ui-navigation`, with nucss's components as the screens' content |
| Glass, a masked view, keyboard and safe area hooks | NitroUI's, as they are |

A nucss component and a NitroUI component can sit in the same tree, in any order. Use NitroUI's own `View` or
`Text` where you want NitroUI's layout and no CSS, for example in code shared with an app that has no stylesheet.

NitroUI's components take no `className`. To style one today:

- **Its box:** wrap it in a `View` and style the wrapper.
- **Its size and place:** its own `layout` prop.
- **Its content:** nucss's components inside it, each with its classes.
- **Its colors, where it takes them as props** (a refresh indicator's tint, a header's tint): a value read from the
  stylesheet with [`useCSSVariable`](JS-VALUES.md).

[The last section](#nitrouis-components-without-a-nucss-one) goes through them one by one.

## Why nucss has components of its own

NitroUI applies a component's props with a fixed set of functions, one per prop, chosen when the component is
registered. A package cannot add a prop to NitroUI's `View`. So `className`, `data-*` and `aria-*` need components
that nucss registers, and those do four things NitroUI's cannot:

- **They are elements for the stylesheet.** Each tells the engine its name (`View`, `Text`, …), its classes, its
  attributes and its states (`:active`, `:focus`, `:disabled`), so selectors match it.
- **They are CSS boxes.** `display: block` and CSS's other initial values, not a flex column
  ([From React Native](FROM-REACT-NATIVE.md)).
- **Their `layout` and `style` props are inline styles.** The component tells the engine which fields a prop sets,
  so CSS fills in the rest and never overwrites what the prop said.
- **They add what CSS has and NitroUI's component lacks:** texts nested in a text; a scroll view whose own padding
  and `display` lay out what scrolls; `pointer-events`, `visibility` and `disabled` on a view; `:focus`, read-only
  and `::placeholder` on a text field; `object-fit` on an image.

Everything else stays NitroUI's: the native views, scrolling, text input, gestures, image loading, animation
methods. `Text`, `ScrollView`, `Image` and `TextInput` are NitroUI's native views. `View` is a native view of
nucss's own, built on NitroUI's view protocol, because it draws the whole CSS box itself: a border per side, any
radii, clipping to the padding box.

## What CSS does to NitroUI's own components

A NitroUI component in the tree is a box the stylesheet sees, without a name:

| Selector | Matches a NitroUI component |
|---|---|
| A class, an attribute, a state | No: it takes no `className`, `data-*` or `aria-*` |
| A type selector (`View`, `Text`) | No: the names are nucss's components |
| `*`, `:first-child`, `:nth-child()`, `:empty` | Yes |
| Through its parent: `.toolbar > *`, `.card :first-child` | Yes |

A rule that matches it paints its box: background, border, radius, shadow, opacity, transform. Its layout stays its
`layout` prop's, with NitroUI's defaults (a flex column), and a border from a rule takes room.

Inherited styles reach it too, as they reach every box. So NitroUI's own `Text` takes the `color`, `font-size` and
other text styles that the CSS of the views around it declares, and they win over its `color` and `fontSize` props:
nucss cannot see which props a NitroUI component was given. Where no ancestor declares a text style, its props show.

More, with the same rules for another package's views: [Views of other packages](THIRD-PARTY-VIEWS.md).

## Props shared by the five

| NitroUI's prop | On nucss's component |
|---|---|
| `layout` | The same fields, and `display` (`'block'`, `'flex'`, `'grid'`, `'none'`). An inline style: field by field it overrides every rule except an `!important` one ([layout](LAYOUT.md)) |
| `style` | The same fields, plus CSS custom properties (`--*`, string or number; [JS values](JS-VALUES.md#inline-custom-properties-from-js)). An inline style: each field overrides the CSS properties it stands for (below) |
| `gestureRecognizers` | Unchanged. On a `View` with `disabled` they are detached until it is enabled again |
| `isUserInteractionEnabled` | Unchanged |
| `ref` | The native view (per component, below) |

nucss adds `className`, `data-*`, `aria-*` and `inert` to all five ([selectors](SELECTORS.md)); the transition and
animation events to `View` and `Text` ([motion](MOTION.md)); `disabled` to `View` and `TextInput`.

What a `style` field overrides:

| `style` field | CSS properties |
|---|---|
| `background` | `background-color`, `background-image` |
| `borderColor` | `border-*-color` |
| `cornerRadius`, `maskedCorners` | `border-*-radius` |
| `cornerCurve` | `corner-shape` |
| `opacity` | `opacity` |
| `translateX`, `translateY`, `translateZ` | `transform`, `translate` |
| `scale`, `scaleX`, `scaleY`, `scaleZ` | `transform`, `scale` |
| `rotate` | `transform`, `rotate` |
| `boxShadow` (`View`) | `box-shadow` |
| `filter` (`Image`) | `filter` |

A value written through a ref (`ref.opacity = 0.5`) is not an inline style: a rule that sets the same property
writes over it at the next restyle. Use the `style` prop, or leave that property out of the CSS.

## `View`

| NitroUI's `View` | nucss's `View` |
|---|---|
| `style.background` as a linear gradient, `style.boxShadow` | The same, drawn by nucss with the rest of the box |
| `style.androidBoxShadowRenderer` | Not a prop. It chooses between two shadow renderers of NitroUI's view; nucss's draws its shadows itself. TypeScript rejects it, and a development build warns when it is passed |
| A flex column that fills by its `layout` | `display: block` |
| `ref`: NitroUI's container view | nucss's view: every method and property of NitroUI's (`getFrame`, `getFrameInWindow`, `animate`, `animateSpring`, `setBackgroundGradient`, `setBoxShadows`, …). `setBoxShadows` takes the shadows only |

`CSSScope` is a thin wrapper over `View` (taking the same props) that provides its layout node to descendant
`useCSSVariable` calls without requiring a `ref` ([JS values](JS-VALUES.md#usecssvariable-and-cssscope)).

## `Text`

| NitroUI's `Text` | nucss's `Text` |
|---|---|
| `children`: a string or strings | Strings, numbers and nested `Text`s, written directly or rendered by any component ([nested text](TEXT.md)) |
| `text` | The same; children win when both are given |
| `color`, `fontSize`, `fontWeight`, `font`, `textAlign`, `lineHeight`, `numberOfLines`, `ellipsizeMode` | The same. Inline styles: they override `color`, `font-size`, `font-weight`, `font-family`, `text-align`, `line-height`, `line-clamp`, `text-overflow` |
| `iosRenderer` | Not a prop. See below |
| `ref`: NitroUI's label | A native view. Typed as NitroUI's `View`: `getFrame`, `animate` and the rest of what every view has |

**`iosRenderer="core-text"`.** NitroUI's Core Text renderer draws a one-line text from the label's own props:
font, size, weight, color, alignment, line height. CSS text styles are attributes laid over the label's text,
and that renderer has no text in the label to lay them over, so `letter-spacing`, `text-decoration`, `font-style`,
`text-transform` and the font features could not apply. nucss's `Text` therefore always uses the `label` renderer;
TypeScript rejects the prop and a development build warns when it is passed.

For a one-line text that changes very often (a timer, a ticker), NitroUI's own `Text` with
`iosRenderer="core-text"` works inside nucss's views. On iOS it is drawn from its props alone. Android has one
renderer, so there the same `Text` also takes the text styles its ancestors' CSS declares
([above](#what-css-does-to-nitrouis-own-components)): give its props the values the CSS around it has, and the two
platforms match.

**The ref.** A `Text` with only strings is NitroUI's label: a cast gives its members (`text`, `lineCount`). A `Text`
with nested texts is a label of nucss's own with the same props and `lineCount`, without `text`. A `Text` inside
another `Text` is a run with no view on screen. `lineCount` is NitroUI's development aid: on iOS it is zero in a
Release build.

```tsx
import { Text } from '@nucss/core'
import type { Label, View as NativeView } from 'nitro-ui-renderer/hybrids'

const title = useRef<NativeView>(null)
<Text ref={title}>One line</Text>
const lines = (title.current as Label).lineCount
```

Inside another `Text`, only `className`, the attributes, `onPress`, `color`, `fontSize`, `fontWeight` and `--*`
custom properties in `style` apply; the other props belong to the outer text.

## `ScrollView`

| NitroUI's `ScrollView` | nucss's `ScrollView` |
|---|---|
| `onScroll`, `showsVerticalScrollIndicator`, `showsHorizontalScrollIndicator`, `contentInsetAdjustmentBehavior`, `isNestedScrollingEnabled` | Unchanged ([scrolling](SCROLL.md#props)) |
| Fills its parent: `layout` defaults to `{ flex: 1, overflow: 'scroll' }` | A box sized by its CSS: give it a height or `flex: 1` |
| Its child is a `ScrollViewContent` you write, with its own `layout` | Write the children directly. The scroll view's own `display`, `padding` and `gap` lay them out |
| `ref`: NitroUI's native scroll view | The same |

## `Image`

| NitroUI's `Image` | nucss's `Image` |
|---|---|
| `image`, `recyclingKey`, `decodeSize`, `androidEnableHardwareBitmap` | Unchanged |
| `resizeMode` | The same. An inline style: it overrides `object-fit` |
| `style.tintColor` | Unchanged |
| `style.filter` (drop shadows) | The same. An inline style: it overrides `filter` |
| The picture may overflow the view | Clipped to the box (`overflow: clip`), as an `<img>` |
| `ref`: NitroUI's image view | The same |

`androidEnableHardwareBitmap` keeps a decoded picture in graphics memory on Android 10 and later. CSS on the image
(`object-fit`, a radius, a mask, `filter: drop-shadow()`, opacity) draws the same with it. NitroUI's own limit
holds: code that draws the view into a `Bitmap` on a software canvas throws while such a picture is shown.

## `TextInput`

nucss's `TextInput` wraps NitroUI's component, so every prop reaches it: `multiline`, `placeholder`, `defaultValue`,
`onTextChanged`, `onSelectionChanged`, `onBeforeTextChange`, and the `ref` with `focus()`, `blur()`, `setText()`,
`text`, `isFocused` and the selection.

| NitroUI's `TextInput` | nucss's `TextInput` |
|---|---|
| A height of 44 points (120 for `multiline`) unless `layout` sets one | The same without a `className`. With one, CSS sizes the field |
| `onBeforeTextChange` | The same; not called while the field is `readOnly`, which keeps its text |
| `isUserInteractionEnabled` | The same; off while the field is `disabled` |
| — | `disabled`, `readOnly`, `editable`; `:focus`, `:disabled`, `:read-only`; `::placeholder` ([selectors](SELECTORS.md#form-states)) |

## NitroUI's components without a nucss one

| Component | How to style it | Limits |
|---|---|---|
| `List` | Its rows are nucss's components. Its box: a `View` around it. Its size: `layout`. Space inside: its `contentPadding` prop | A row is a tree of its own: a rule reaches it from inside the row and from the document root (`.dark .card`), not from the elements around the list. More in [scrolling](SCROLL.md) |
| `RefreshControl` (a prop of `List`) | `tintColor` takes a color from JS | No CSS |
| `MaskedView` | The mask and the content can be nucss's views. CSS's own tool is `mask-image` on any view | No `className` on the masked view itself |
| `ScrollViewContent` | Not needed with nucss's `ScrollView` | — |
| `nitro-ui-glass` | A `View` around the glass view ([views of other packages](THIRD-PARTY-VIEWS.md)) | Keep `opacity` and broad rules off it |
| `nitro-ui-navigation` | Screens are nucss's views. Bars take their colors from navigator options | Bars take no CSS |

## How it is tested

- `packages/core/test/props.ts` lists every prop of NitroUI's components by name with what nucss does with it. A
  prop NitroUI adds or removes fails the type check there, and `props.test.ts` checks each row against the setters
  nucss registers.
- The app's tests read the props back from the native views on both platforms
  (`bench/harness/components.harness.tsx`, `scroll-events.harness.tsx`, `list.harness.tsx`).

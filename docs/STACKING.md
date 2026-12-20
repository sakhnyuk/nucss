# Stacking, visibility, presses, `position: fixed`, truncation

What `z-index`, boxes turned in 3D, `visibility`, `pointer-events`, `position: fixed`, `display: contents`,
`white-space: nowrap` and `text-overflow` do in nucss, and where the result differs from CSS on purpose.

## `z-index`

Native views can be ordered among their siblings only, so every parent is a stacking context. A parent orders its
children in CSS's four groups: negative `z-index`, in flow, positioned or `z-index: 0`, positive `z-index`. Inside a
group the order is by value, then by `order` for flex and grid items, then tree order. Painting and hit-testing
follow that order.

As in CSS, `z-index` applies to positioned boxes and to flex and grid items, and does nothing on a static block.

React Native's `zIndex` also orders siblings only, but without the groups. There an `absolute` view written before
static siblings lies under them. Here, as on the web, it lies over them.

The result equals Chrome's whenever the overlapping boxes are siblings, or their parent is a stacking context in CSS
(`opacity` below 1, `transform`, `isolation: isolate`, `position: fixed`, a positioned box with a `z-index`). A box
never rises above its parent's later siblings, so an [overlay](#overlays) is mounted at the root.

## Boxes turned in 3D

A box turned in 3D (`rotateX()`, `perspective()`, a parent's `perspective`) is drawn flat in its parent's plane, as
CSS draws it without `transform-style: preserve-3d`, which nucss does not draw. Siblings keep the order above: a box
tilted toward the viewer never shows through the box after it, and one tilted away never hides behind the box before
it. A parent's `perspective` reaches each child as seen from where the child is.

On iOS, Core Animation sorts sibling layers by their depth, so the painter gives a layer turned in 3D a matrix that
keeps its picture and puts every point of it at depth 0, with the parent's perspective taken in. On Android a view
draws its 3D matrix flat by itself, and a parent's `perspective` is not drawn ([iOS and Android](PLATFORMS.md)).

## `visibility`

`visibility: hidden` keeps the box's place in the layout, draws nothing and takes no press. The property inherits, so
a child with `visibility: visible` still draws and takes presses. `collapse` is `hidden`, as in Chrome outside
tables.

## `pointer-events`

A view with `pointer-events: none` is no target of a press: the press goes to what is behind it. The property
inherits. A descendant with `pointer-events: auto` takes its presses. Ancestor recognizers still see the touch,
but the innermost tap wins by default. To recognize both taps, return `true` from
`shouldRecognizeSimultaneouslyWith` for that pair. `visibility: hidden` and `display: contents` follow the same rule.

## `position: fixed`

A fixed box is laid out against the viewport, out of flow. The viewport is the window in a plain app and a screen's
view under a navigator. `env(safe-area-inset-*)` works for its insets, and `z-index` applies to it.

An ancestor with a `transform` (or `translate`, `rotate`, `scale`), a `perspective`, a `filter` or a
`backdrop-filter` is the containing block instead, also for its `absolute` descendants, as CSS defines.
`container-type` makes none, as in Chrome.

## `display: contents`

The box is gone. Its children are laid out as its parent's: they are flex or grid items of the parent, sorted by
`order` there, and their percentages and containing block are the parent's. Selectors and inheritance still see the
element. It draws nothing and takes no press. On an `Image` or a `TextInput` it is `display: none`, as CSS has it for
replaced elements and form controls.

## Truncation

On a `Text`:

- `white-space: nowrap` draws one line that never wraps. Its min-content and max-content sizes are the whole line,
  so a flex item keeps its line unless an `overflow` other than `visible` takes its automatic minimum to 0.
- `text-overflow: ellipsis` ends a cut line with an ellipsis when the text's own `overflow` clips its inline axis, as
  in CSS. Otherwise the line is cut at the box's edge.
- Tailwind's `truncate` sets the three properties together.

## Overlays

A dialog, a sheet or a toast gets over the page by being mounted in one host view at the end of the app's root.

- The host has `position: absolute; inset: 0; pointer-events: none`. It must be a child of the layout root, with no
  offset and no clipping ancestor.
- Each overlay sits in a `display: contents` view and is written as on the web: `position: fixed; inset: 0;
  z-index: 50`.

NitroUI's renderer portal is not exported and can't be used for this. The showcase's Docs page "Stacking and
presses" shows each property of this page.

## Differences from CSS

| Case | CSS (Chrome) | nucss |
|---|---|---|
| A `z-index` inside a parent that is no stacking context in CSS | Can rise above the parent's later siblings | Stays inside its parent |
| A negative `z-index` whose parent is no stacking context | Goes under the parent's background | Stays above it |
| The part of a box outside its parent's box | Takes presses | Takes none: UIKit and Android test the parent's box first |
| `pointer-events: none` on a `ScrollView` with a `pointer-events: auto` child | The scroll container takes no press | It still takes presses on its own area |
| A fixed box inside a `ScrollView` | Stays pinned | Scrolls with the content |
| A fixed box under an `overflow: hidden` ancestor that is not its containing block | Not clipped | Clipped |
| The stacking of a fixed box | In the nearest stacking context of CSS | In its parent's order |
| `display: contents` on a `Text` or a `ScrollView` | No box | Keeps a box of its own |
| The children of a `display: contents` box | Ordered among the box's siblings | Ordered among themselves |
| A `nowrap` line with `overflow: visible` | Overflows the box | Cut at the label's box |

## Cost

A tree that uses none of these properties pays nothing for them: a parent whose children are in tree order needs no
extra work, and a node keeps one byte of flags.

## How it is tested

- Chrome scenarios cover every section (`conformance/css/scenarios/`: `stacking/*`, `visibility/*`,
  `pointer-events/*`, `position/fixed-*`, `contents/*`, `truncate/*`). The z-index differences are scenarios marked
  `departs`.
- The app's tests press through each case, by `hitTest` on iOS and by real presses on Android
  (`bench/harness/stacking.harness.tsx`).
- Boxes turned in 3D among overlapping siblings are read by their pixels, against Chrome's
  (`bench/harness/paint.harness.tsx`, `conformance/css/paint-chrome.ts` `flat-3d/*`).

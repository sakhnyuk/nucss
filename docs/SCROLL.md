# Scrolling

Scrolling belongs to NitroUI. nucss has no scroll view of its own: it styles NitroUI's scroll view and lays out its
content. This page says what CSS decides, what NitroUI's props decide, and what the limits are.

## `ScrollView`

```tsx
import { ScrollView, View } from '@nucss/nitro-ui'

<ScrollView className="feed">
  <View className="post" />
  <View className="post" />
</ScrollView>
```

```css
.feed { height: 256px; padding: 16px; }
.post { height: 160px; }
```

`ScrollView` is NitroUI's scroll view with a `className`. Its own style is `overflow: auto` on both axes, as a
browser's `<div style="overflow: auto">`.

- **It needs a size.** It is a box like any other: without a size it is as tall as its content, and nothing scrolls.
  Give it a height, or `flex: 1` in a flex column with `min-height: 0` on the flex parents up to the sized ancestor.
  React Native's `ScrollView` fills its parent by default; this one doesn't.
- **Its `display`, `padding` and `gap` lay out its children.** There is no content container, so nothing like React
  Native's `contentContainerStyle`. The padding is part of what scrolls, as in CSS.
- **Only `ScrollView` scrolls.** `overflow: auto` or `scroll` on a `View` clips and does not scroll, without a
  warning. A view's native class is chosen before its CSS is known, as in React Native.

## `overflow` on a `ScrollView`

| Value | Result |
|---|---|
| `auto` or `scroll` (the default) | The axis scrolls when the content is larger than the scroll view along it |
| `overflow-x: hidden` or `clip` | The x axis never scrolls. The content is clipped at the scroll view's edge |
| `overflow-y: hidden` or `clip` | The same for the y axis |
| `visible` on one axis | Scrolls like `auto` when the other axis is not `visible`, by CSS's own rule |

A horizontal row:

```css
.row { overflow-x: auto; overflow-y: hidden; display: flex; gap: 12px; }
.row > .card { flex-shrink: 0; width: 240px; }
```

```tsx
<ScrollView className="row">{cards}</ScrollView>
```

## Props

NitroUI's own props of its scroll view pass through unchanged ([components](COMPONENTS.md#scrollview)):

| Prop | What it sets |
|---|---|
| `onScroll` | A function called with `{ contentOffset: { x, y } }` whenever the content moves: under a finger, in a deceleration, in a bounce |
| `showsVerticalScrollIndicator`, `showsHorizontalScrollIndicator` | The scroll indicators. CSS's `scrollbar-width` is not read |
| `contentInsetAdjustmentBehavior` | iOS: how the safe area is added to the scrollable area |
| `isNestedScrollingEnabled` | Android: the scroll view scrolls before a scrolling parent takes the drag. Off by default |
| `ref` | NitroUI's native scroll view |

```tsx
import { ScrollView, type ScrollEvent } from '@nucss/nitro-ui'

<ScrollView className="feed" onScroll={(event: ScrollEvent) => setScrolled(event.contentOffset.y > 0)}>
  {posts}
</ScrollView>
```

The offset counts from where the content rests: a CSS border or padding on the scroll view does not shift it. The
handler runs for every frame of a scroll, on the thread that renders.

## Styling the scroll view's box

A `ScrollView` takes the box properties any view takes: background, border, radius, shadow, outline, `clip-path` and
mask. They stay in place while the content scrolls, also during a bounce and under a navigation bar.

A border is outside what scrolls: the content starts at the padding box and never covers the border. The scroll view
clips its content at its edge. Under `dir="rtl"` or `direction: rtl`, a horizontal `ScrollView` starts scrolled to its
right edge so its first child is visible on the right and pans left toward the remaining children. While the scroll
position remains at the start (right) edge, adding or growing content re-anchors the offset to the new right edge; once
scrolled away from the start edge, dynamically inserting content keeps the current pixel offset from the left edge
rather than scroll-anchoring.

## A long row or column: NitroUI's `List`

A `ScrollView` creates and lays out every child, on screen or not. For many items use NitroUI's `List`, which
recycles its cells and scrolls along either axis; nucss's components work as its cells:

```tsx
import { List, ListDataSource } from 'nitro-ui-renderer'
import { Text, View } from '@nucss/nitro-ui'

const source = new ListDataSource<{ card: { title: string } }>()
source.replaceData(cards.map((c) => ({ key: c.id, type: 'card', data: c })))

<View className="shelf">
  <List
    horizontal
    dataSource={source}
    estimatedItemSize={240}
    layout={{ flex: 0, height: 160 }}
    renderers={{ card: ({ item }) => <View className="card"><Text>{item.data.title}</Text></View> }}
  />
</View>
```

- The list is NitroUI's own component: it takes `layout` and `style` props and no `className`. Style its box with a
  `View` around it, and give it its size through `layout`. In a horizontal list a cell is as tall as the list and as
  wide as its content or its CSS `width`.
- Each cell is a tree of its own. A rule reaches a cell's elements from inside the cell and from the document root
  (`.dark .card`), not from the elements around the list (`.sidebar .card`). A cell's `position: fixed` and its
  percentages of the root refer to the cell.

## Limits

| What | Result, and what to do |
|---|---|
| Scrolling from code, a start offset | Not available: NitroUI's scroll view has no method for it. Its `List` has `anchorItem` |
| Pull to refresh | Not on a `ScrollView`. NitroUI's `List` has it |
| `position: sticky` | A warning. The box stays in flow |
| `scroll-snap-*`, `scroll-padding-*`, `scroll-margin-*`, `overscroll-behavior`, `scroll-behavior`, `scrollbar-*` | A warning, no effect |
| A `hidden` axis | Nothing scrolls it. A browser still can by script |
| `pointer-events: none` on a `ScrollView` with a `pointer-events: auto` child | The scroll view still takes presses on its own area ([stacking](STACKING.md)) |
| `clip-path`, Android | Not drawn, as on any view |
| An outer `box-shadow`, an outline outside the box | Not tested. The scroll view clips at its own edge: if they are cut, put them on a `View` around it |

## How it is tested

The app's tests paint a scroll view with a background, a gradient, borders, radii, an inset shadow, an inner outline,
a clip path (iOS) and a mask, scroll it along both axes under a border and padding, and press a cell of a row
scrolled sideways (`bench/harness/scroll-style.harness.tsx`); they read `onScroll`'s offsets on both axes
(`bench/harness/scroll-events.harness.tsx`), and render nucss's components as cells of NitroUI's `List` on both
platforms (`bench/harness/list.harness.tsx`).

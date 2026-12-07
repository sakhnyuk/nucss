# Layout

Layout follows CSS: block, flexbox and grid, with positioned boxes and container queries. nucss's `View`, `Text`,
`ScrollView`, `Image` and `TextInput` are CSS boxes whether or not they have a `className`.

## Defaults

The defaults are the web's, not React Native's. [From React Native](FROM-REACT-NATIVE.md) lists every difference.

| Property | Default |
|---|---|
| `display` | `block`. `flex-direction`, `gap` and `align-items` need `display: flex` |
| `flex-direction` | `row` |
| `flex-shrink` | `1` |
| `box-sizing` | `content-box`. `base.css` makes it `border-box` |
| `position` | `static`. `top` and `left` do nothing until the box is positioned |

## Units

`px` is a point on iOS and a dp on Android. `rem` is the document root's font size and follows the system's text
size. `em`, `%`, `fr`, the viewport units (`vw`, `svh`, `dvh`), the container units (`cqw`), `calc()`, `min()`,
`max()`, `clamp()` and `env(safe-area-inset-*)` work. `pt`, `ch`, `cm` and the other units are dropped with a
warning: [CSS support](CSS-SUPPORT.md#units).

## The `layout` prop

NitroUI's `layout` prop is the view's inline style. Field by field, it overrides every rule except an `!important`
one. On nucss's components it also takes `display`: `'block'`, `'flex'`, `'grid'` or `'none'`.

The `style` prop and a `Text`'s own props (`color`, `fontSize`, `numberOfLines`) override CSS the same way. A view
whose `style` prop sets `boxShadow` while CSS gives it a background or a border draws both.

NitroUI's own components keep NitroUI's `layout` behavior. Rules that match them (`*`, `.card > *`) apply on top
([components](COMPONENTS.md#what-css-does-to-nitrouis-own-components)).

## Scrolling

Only the `ScrollView` component scrolls. `overflow: auto` or `scroll` on a `View` clips and does not scroll. See
[scrolling](SCROLL.md).

## Content-sized elements

- A `Text` does not shrink below its widest word (`min-width: auto`).
- An `Image` has no size of its own. Give it `width` and `height`, or one of them and `aspect-ratio`. `object-fit`
  sets how the picture fills the box.

## Order of painting

`z-index` orders a parent's children only: [stacking](STACKING.md).

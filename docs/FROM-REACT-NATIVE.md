# Coming to `@nucss/nitro-ui` from React Native

<a id="from-react-native"></a>

Where `@nucss/nitro-ui` differs from what a React Native developer expects, and the CSS rule behind each difference.
The `@nucss/nitro-ui` components (`View`, `Text`, `ScrollView`, `Image`, `TextInput`) are CSS boxes, with a `className`
or without, and Chrome is the reference. NitroUI's own components keep NitroUI's `layout` semantics.

If you are staying on stock React Native Fabric instead of NitroUI, see [`@nucss/rn`](RN-FULL.md) (Full) and
[`@nucss/rn-lite`](RN-LITE.md) (Lite).

## What you meet first

- **A box is `display: block`**, not a flex column, and a flex container is a `row`.
- **A component inside a `Text` must render a `Text` or nothing, not a bare string.** An i18n component such as
  `<Trans>`, or a fragment with `{' '}`, stops NitroUI's renderer there. Write a nested `Text`, or call a function
  that returns the string.
- **White space in a `Text` stays as written**, unlike the web.
- **Only a `ScrollView` scrolls**, and it needs a height or `flex: 1`.
- **`top` and `left` do nothing** until the box has `position: relative`.

## Defaults

A nucss component starts from CSS's initial values, with or without a `className`. Its `layout` prop is its inline
style: it beats every rule except an `!important` one, field by field.

| | React Native, and NitroUI's own components | `@nucss/nitro-ui` | Why |
|---|---|---|---|
| `display` | `flex`, a column | `block`: children stack, each the full width. `flexDirection`, `alignItems`, `gap` do nothing until `display: flex` (in CSS or `layout={{ display: 'flex' }}`) | CSS Display 3; flex properties apply to flex containers only |
| `layout.display` | none (only `'none'` through unmounting or `hideInstance`) | `'block' \| 'flex' \| 'grid' \| 'none'` | the web allows `style="display: flex"` |
| `flex-direction` | `column` | `row` | CSS Flexbox 1 |
| `flex-shrink` | `0` | `1` | CSS Flexbox 1 |
| `min-width`, `min-height` of a flex item | `0` | `auto`: an item does not shrink below its content | CSS Flexbox 1 §4.5 |
| `align-content` | `flex-start` | `normal`: lines stretch | CSS Box Alignment 3 |
| `box-sizing` | `border-box` | `content-box`: `width` excludes padding and border. Import `@nucss/nitro-ui/base.css` for `border-box` | CSS Box Sizing 3 |
| `position` | `relative`: insets move the view | `static`: insets do nothing until `position: relative` | CSS Position 3 |
| `position: absolute` is placed in | its parent | its nearest positioned ancestor | CSS Position 3 |
| Vertical margins of siblings | add up | collapse: the larger wins | CSS 2 §8.3.1 |
| A `ScrollView` without a size | fills its parent (`flexGrow: 1`) | sizes to its content. Give it a height or `flex: 1` | CSS Overflow 3: a scroll container is a box like any other |
| An `Image` | NitroUI's view, its picture overflowing as the view clips | clips its picture to its box (`overflow: clip`) | HTML: `img { overflow: clip }` |
| Color and font of a `Text` without a class | the platform's label | inherited from its ancestors; the platform's label at the root | CSS Cascade 5: `color` and the font properties inherit |
| `rem` | none: font sizes are points that follow the text size unless `allowFontScaling={false}` | the root's `font-size`: 16 pt times the system's text size. `:root { font-size: 18px }` fixes it, and `rem` stops following the setting | CSS Values 4 §6.1.1 |
| A theme switch | a context or a store read by every component | a class or attribute on `documentElement`: rules match it, and its custom properties reach every tree | the web's `document.documentElement` |

## Stacking, presses and truncation

More in [stacking](STACKING.md).

| | React Native | `@nucss/nitro-ui` | Why |
|---|---|---|---|
| Paint order of siblings | tree order; `zIndex` reorders | negative `z-index`, then in-flow boxes, then positioned boxes and `z-index: 0`, then positive `z-index`. Within a group: `order` for flex and grid items, then tree order | CSS 2 Appendix E; Flexbox §5.4 |
| An `absolute` view written before static siblings | under them | over them | positioned boxes paint after in-flow ones |
| `zIndex` on a static view | reorders it | nothing on a static block; applies on a flex or grid item | CSS Position 3 |
| `zIndex` across parents | siblings only | siblings only: every parent is a stacking context. CSS lets a box rise above its parent's later siblings | views are ordered among siblings on both platforms |
| Hiding without unmounting | `opacity: 0` (still takes touches on Android), `display: 'none'` (no layout) | `visibility: hidden`: keeps its place, draws nothing, takes no press. A child with `visibility: visible` still shows | CSS Display 3 §4 |
| One-line text with an ellipsis | `numberOfLines={1}` | `truncate` (`overflow: hidden; text-overflow: ellipsis; white-space: nowrap`); `line-clamp-*` for several lines | `text-overflow` applies only where `overflow` clips |
| Touches through a view | `pointerEvents="none"`, `"box-none"` | `pointer-events: none` inherits, and a child with `auto` takes presses again: React Native's `box-none` | CSS UI 4 |
| A wrapper with no box | none | `display: contents`: its children are laid out as its parent's; it draws nothing and takes no press | CSS Display 3 §2.5 |
| `position: fixed` | none | against the window, or the nearest ancestor with a `transform` or `filter` | CSS Position 3 |

## Painting

| | React Native | `@nucss/nitro-ui` | Why |
|---|---|---|---|
| Colors per scheme | one scheme for the app (`useColorScheme`, `PlatformColor`) | `light-dark()` follows the element's own `color-scheme`: a `color-scheme: dark` card is dark in a light app | CSS Color 5 |
| `overflow: 'hidden'` with a radius and a border | children clipped at the outer edge | children clipped to the padding box, with the inner radii. iOS clips at the outer edge and draws the border over the children | CSS Overflow 3 §3, Backgrounds 3 §5.3 |
| Placeholder color | `placeholderTextColor` | `::placeholder { color; font-size; … }`, Tailwind's `placeholder:text-*`; the platform's color when CSS sets none | CSS Pseudo 4 §4.5 |
| Background and mask images | `ImageBackground`; no masks | `background-image`, `mask-image: url(…)` of an SVG, PNG, JPEG or WebP beside the CSS, or a `data:` URL | CSS Backgrounds 3, Masking 1 |
| An icon in the text's color | `tintColor` | `background-color: currentColor` with a `mask-image` | CSS Masking 1 |
| Animating to `height: 'auto'` | not possible: `Animated` needs numbers | a `height` transition reaches `auto` with `interpolate-size: allow-keywords` | CSS Values 5 |

## Scrolling

Scrolling is NitroUI's scroll view: nucss styles it and lays out its content. More in [scrolling](SCROLL.md).

| | React Native | `@nucss/nitro-ui` | Why |
|---|---|---|---|
| What scrolls | `ScrollView`, `FlatList` | `ScrollView` and NitroUI's `List`. `overflow: auto` on a plain `View` clips | a native view's class is chosen when it is created, before its CSS is known |
| `horizontal` | a prop | none: a `ScrollView` scrolls every axis its content overflows. A row is `overflow-x: auto; overflow-y: hidden; display: flex` | CSS Overflow 3 |
| `scrollEnabled={false}` | a prop | `overflow: hidden` on the `ScrollView`, or on one axis | a `hidden` axis is not scrolled by a drag |
| `contentContainerStyle` | styles the content view | none: the `ScrollView`'s own `display`, `padding`, `gap` lay out its children, and its padding scrolls with them | a CSS scroll container has no content box of its own |
| `showsVerticalScrollIndicator`, `showsHorizontalScrollIndicator`, `contentInsetAdjustmentBehavior`, `nestedScrollEnabled` | props | NitroUI's props (`isNestedScrollingEnabled` for the last) | component behavior is NitroUI's |
| `onScroll` | a prop; the event is `nativeEvent.contentOffset` and more | NitroUI's prop: the event is `{ contentOffset }`. No `scrollEventThrottle`: every frame is reported | component behavior is NitroUI's |
| `scrollTo`, `refreshControl` | a method and a prop | none on `ScrollView`; NitroUI's `List` has `refreshControl` and `anchorItem` | NitroUI has none |
| `stickyHeaderIndices` | a prop | none: `position: sticky` warns and the box stays in flow | planned ([roadmap](../ROADMAP.md#scrolling)) |
| `snapToInterval`, `snapToOffsets`, `pagingEnabled`, `decelerationRate` | props | none: `scroll-snap-*` warn | planned |
| `bounces`, `overScrollMode` | props | none: `overscroll-behavior` warns, and the platform's bounce or stretch stays | planned |

## Text

More in [nested text](TEXT.md).

| | React Native | `@nucss/nitro-ui` | Why |
|---|---|---|---|
| A `Text` inside a `Text` | part of the paragraph, styled by `style` | the same, styled by CSS as an inline element, through any component | CSS Display 3: an inline box |
| A `View` or an `Image` inside a `Text` | an inline view | an error | a native label draws characters only |
| Box styles on a nested `Text` (`padding`, `margin`, `borderRadius`) | partly applied | not applied; a debug build reports it | a label's range has no box |
| White space in a `Text` | as written | as written. CSS would collapse spaces and turn a line break into a space | React Native's behavior is kept |
| A pressed nested `Text` inside a pressable parent | only the text's `onPress` | iOS: the same. Android: the parent's tap recognizer runs too | NuCSS handles text presses outside NitroUI's gesture arbitration on Android |

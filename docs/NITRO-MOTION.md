# Motion in NitroUI

Start with [transitions and animations](MOTION.md). To expand a panel to its
content height, opt in to keyword interpolation.

```css
.panel { height: 0; overflow: hidden; interpolate-size: allow-keywords; transition: height 250ms; }
.panel[data-state='open'] { height: auto; }
```

## What works

The following details describe NitroUI.

- **Transitions** of transforms, opacity, colors, borders, radii, shadows, outlines, `filter`, `clip-path` and layout
  properties (`width`, `height`, `padding`, `margin`, `gap`), with every easing function and `-nuc-spring()`, delays
  and reversing in flight. `transition-behavior: allow-discrete` for discrete values.
- **`@keyframes`** with the four directions and fill modes, delay, pause, an easing per keyframe, several animations
  on one element and `animation-composition`.
- **Entering and leaving:** `@starting-style`, and `display` with `allow-discrete`, so an element can fade out before
  it stops being displayed.
- **Layout properties** animate by laying the tree out at every frame, as in a browser.
- **`height: auto`** and the other sizing keywords interpolate with a length when the element has
  `interpolate-size: allow-keywords`. So does `calc-size()` in `width` and `height`.

## Events

`View` and `Text` take `onTransitionRun`, `onTransitionStart`, `onTransitionEnd`, `onTransitionCancel`,
`onAnimationStart`, `onAnimationIteration`, `onAnimationEnd` and `onAnimationCancel`. A handler receives
`{ propertyName, elapsedTime }` or `{ animationName, elapsedTime }`. An event can differ from the screen by less than
a frame.

## Limits

| What | Result |
|---|---|
| A node removed from React | Removed at once: there are no exit animations |
| Scroll-driven and view-driven timelines | Not supported |
| A change of the inline `style` prop, or between a `Text`'s `color` prop and a CSS color | No transition |
| A nested `Text` | No transitions or animations: its values apply at once |
| `min-*`, `max-*` and `flex-basis` keywords, grid tracks | Change at once |
| `ScrollView`, `Image`, `TextInput` | Take no event props |
| A `@starting-style` value that can't interpolate with the element's own (`height: auto`) | The element's own value shows at once |
| A `box-shadow` in `@starting-style`, iOS | Not used |
| A text's font size animated over a large subtree | Drops frames: every frame is a full layout |
| Android | Animations run on the UI thread, which JavaScript shares: a long commit drops frames ([platforms](PLATFORMS.md)) |

How motion is built, tested and how fast it is: [motion internals](internals/MOTION.md).

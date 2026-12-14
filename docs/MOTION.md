# Motion: transitions and animations

CSS transitions and animations run on both platforms with no animation library. The engine decides what moves, as CSS
defines it, and the platform plays it. React renders nothing while an element moves.

```css
.button { transition: transform 150ms, background-color 150ms; }
.button:active { transform: scale(0.97); }

@keyframes pulse { 50% { opacity: 0.5; } }
.dot { animation: pulse 1s infinite; }

.toast { transition: opacity 200ms, translate 200ms; @starting-style { opacity: 0; translate: 0 12px; } }

.panel { height: 0; overflow: hidden; interpolate-size: allow-keywords; transition: height 250ms; }
.panel[data-state='open'] { height: auto; }
```

## React Native Fabric

The panel example above uses NitroUI. Neither [Full](RN-FULL.md) nor [Lite](RN-LITE.md) supports
`interpolate-size: allow-keywords`. Animate between explicit lengths where supported.
In Full, write the longhand for a color animation.

```css
@keyframes highlight {
  from { background-color: red; }
  to { background-color: blue; }
}
```

Inside `@keyframes`, even `background: red` expands to include the non-animatable
`background-image`. Full can drop the entire shorthand with a warning. Ordinary background
declarations outside keyframes follow the usual cascade.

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

## Reduced motion

The system's Reduce Motion setting (Remove animations on Android) is `prefers-reduced-motion`. As on the web, nothing
is switched off automatically: write the media query.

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

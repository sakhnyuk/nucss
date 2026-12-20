# Motion: transitions and animations

CSS transitions and animations run on both platforms with no animation library. The engine decides what moves, as CSS
defines it, and the platform plays it. React renders nothing while an element moves.

```css
.button { transition: transform 150ms, background-color 150ms; }
.button:active { transform: scale(0.97); }

@keyframes pulse { 50% { opacity: 0.5; } }
.dot { animation: pulse 1s infinite; }

.toast { transition: opacity 200ms, translate 200ms; @starting-style { opacity: 0; translate: 0 12px; } }
```

## Reduced motion

The system's Reduce Motion setting (Remove animations on Android) is `prefers-reduced-motion`. As on the web, nothing
is switched off automatically: write the media query.

## React Native Fabric

[Animate a press in Full or Lite](RN-MOTION.md). Both profiles support transitions
and keyframes. Use explicit lengths for a height transition.

## NitroUI

[Animate a panel to its content height](NITRO-MOTION.md) with `interpolate-size`.

- <a id="what-works"></a>[What works](NITRO-MOTION.md#what-works)
- <a id="events"></a>[Events](NITRO-MOTION.md#events)
- <a id="limits"></a>[Limits](NITRO-MOTION.md#limits)

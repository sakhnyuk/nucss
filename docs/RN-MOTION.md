# Motion in React Native

With Full or Lite, put the transition on the resting state so it runs both ways.

```tsx
import { Pressable, Text } from 'react-native'
import './button.css'

export function Save({ onSave }: { onSave: () => void }) {
  return (
    <Pressable className="save" onPress={onSave}>
      <Text>Save</Text>
    </Pressable>
  )
}
```

```css
.save { transition: opacity 150ms; }
.save:active { opacity: 0.65; }
@media (prefers-reduced-motion: reduce) {
  .save { transition: none; }
}
```

Press and release the button. With reduced motion enabled, the opacity changes immediately.

## Events

Use `onTransitionEnd` for a completed transition and `onAnimationEnd` for a completed
keyframe animation. Handle cancellation separately with `onTransitionCancel` or
`onAnimationCancel`.

## Limits

Neither [Full](RN-FULL.md) nor [Lite](RN-LITE.md) supports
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

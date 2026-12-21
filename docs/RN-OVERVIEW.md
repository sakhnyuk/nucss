# NuCSS for React Native

Style React Native views with CSS in a Fabric app. Import a CSS file, put `className`
on a component, and let the native engine apply the rules when React renders the view.

```tsx
import { Text, View } from 'react-native'
import './notice.css'

export function Notice() {
  return (
    <View className="notice">
      <Text>Ready to board</Text>
    </View>
  )
}
```

```css
/* notice.css */
.notice {
  padding: 12px;
  color: #b5410e;
}
```

The label inherits the color from the view. The padding belongs to the view alone.
Both React Native packages support this example, CSS variables, selectors such as `:has()`,
transitions and [Tailwind CSS](RN-TAILWIND.md).

## Full vs Lite

Choose one package per app. The choice determines how much layout and painting
NuCSS takes on.

| | Full | Lite |
|---|---|---|
| Package | `@nucss/rn` | `@nucss/rn-lite` |
| Layout | Yoga plus Taffy for features such as Grid and container queries | Yoga |
| Drawing | React Native views plus native CSS painters for gradients and masks | Standard React Native views |
| Minimum OS | iOS 16, Android API 24 | iOS 15.1, Android API 24 |

Use [Full](RN-FULL.md#setup) for CSS Grid, container queries or custom painting.
Use [Lite](RN-LITE.md#setup) when your layout fits Yoga and you want to keep stock
views. In Lite, the compiler warns about unsupported declarations and drops them.

## Next steps

See [how NuCSS connects to Fabric](RN-HOW-IT-WORKS.md), then follow the installation
guide for [Full](RN-FULL.md#setup) or [Lite](RN-LITE.md#setup). If you change packages,
[update the imports and rebuild the app](RN-SETUP-OPTIONS.md#switching-from-lite-to-full).

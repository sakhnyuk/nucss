# NuCSS for NitroUI

Use `@nucss/nitro-ui` to style native views with CSS. The package provides components,
a bundler plugin and a layout engine. NitroUI renders the views. NuCSS replaces its
default layout engine and computes the position and size of every view.

```tsx
import { Text, View } from '@nucss/nitro-ui'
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

The label inherits the color. The layout engine includes the padding when it sizes
the parent. The same components support CSS Grid, container queries, gradients,
masks and [Tailwind CSS](NITRO-TAILWIND.md).

## Connect the package

The [installation guide](GETTING-STARTED.md) shows where to set
`@nucss/nitro-ui/layout` as the layout engine and add the bundler plugin in `app.json`.
Import the [CSS components](COMPONENTS.md) from `@nucss/nitro-ui` so the engine
receives their classes, attributes and interaction states.

## Next steps

Follow [how NuCSS computes frames for NitroUI](NITRO-HOW-IT-WORKS.md), then try
[laying out a screen](LAYOUT.md) or [styling a third-party view](THIRD-PARTY-VIEWS.md).

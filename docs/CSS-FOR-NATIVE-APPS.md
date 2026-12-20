# What CSS brings to native apps

Set the color and type on a `View` once. Both labels inside `GateLabels` inherit them, even
through another `View`. The same stylesheet works in React Native Full, React Native Lite and NitroUI.

<!-- host-imports -->

For NitroUI, import `Text` and `View` from `@nucss/nitro-ui` instead of `react-native`.

<!-- /host-imports -->

```tsx
import { Text, View } from 'react-native'
import './gate.css'

function GateLabels() {
  return (
    <View>
      <Text>Gate D7</Text>
      <Text className="previous">
        Was D12
      </Text>
    </View>
  )
}

export function Gate() {
  return (
    <View className="gate">
      <GateLabels />
    </View>
  )
}
```

```css
/* gate.css */
.gate {
  color: #e11d48;
  font-size: 20px;
  font-weight: 700;
  line-height: 1.5;
  padding: 12px;
}
```

Both labels have a line height of 30 (1.5 × 20). Only the outer box gets padding.
The component boundary doesn't interrupt inheritance. The engine follows the views
that the components render across all three packages.

## Give one label its own color

Add this rule to the stylesheet.

```css
.previous { color: #475569; }
```

“Was D12” turns gray. It still inherits the size, weight and line height.

**The cascade** picks the winning declaration for a property on one element.
**Inheritance** gives a child its parent's computed value for an inherited property
when the child has no declaration of its own. Even a very specific rule on the
parent can't beat the child's own color. Check the child's inline styles, too.

## Select a parent from its children

Remove the gray override and try the [gate change](CASCADE.md#which-color-wins).
Render the second label only when there is a previous gate.

```css {2-4}
.gate { --accent: #b5410e; }
.gate:has(.previous) {
  color: var(--accent);
}
@media (prefers-color-scheme: dark) {
  .gate {
    --accent: #ffb36b;
    color: white;
  }
}
```

With the previous gate visible, the more specific selector wins on the parent.
Both labels inherit the accent. In dark mode the variable changes, so the accent
gets lighter. Follow [the cascade](CASCADE.md) to see each winning declaration.

<!-- gate-demo -->

## Respond to a change

Try a window breakpoint without measuring the screen in JavaScript.

```css
@media (min-width: 640px) {
  .gate { padding: 24px; }
}
```

For a pressed state, use `:active` on a pressable control. For a change in the
view tree, try [selectors in React Native](RN-STYLING.md#interactive-states)
or [selectors in NitroUI](SELECTORS.md).

## Read a token in JavaScript

A label can inherit its color directly. A map marker that expects a color prop
can read the same token with [useCSSVariable](JS-VALUES.md#hooks-and-packages).
Pass the gate's ref for a local token, or define a shared token on `:root`.

## Choose layout and painting

- **React Native Lite** keeps Yoga and stock views. Use Flexbox for a row of flight details.
- **React Native Full** adds Grid, container queries and native painting for effects such
  as gradients and masks. Taffy lays out Grid subtrees inside the surrounding Yoga tree.
  [Switching from Lite to Full](RN-SETUP-OPTIONS.md#switching-from-lite-to-full) requires a native rebuild.
- **NitroUI** uses [its own components](COMPONENTS.md) and the NuCSS layout provider.
  Taffy computes the frames and NitroUI applies them.

Explore the [boarding pass](../README.md#one-boarding-pass-two-apps) in Full and NitroUI. Check each declaration
and its platform limits before using it. [How NuCSS works](HOW-IT-WORKS.md) follows
a stylesheet from the build to the screen.

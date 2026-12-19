# Styling React Native components

Full and Lite use the same JSX and selector APIs. Import a stylesheet from your
app and put a class on the React Native component you want to style.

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

## Inheritance and selectors

```css
.save {
  color: white;
  font-weight: 700;
  padding: 12px;
  background-color: #136546;
}
```

The label inherits the button's color. Padding belongs to the button.
A component you write can render a whole subtree of views. Forward `className`
to the view you want a rule to match. A child's own text color overrides
an inherited color. Explicit inline values beat normal declarations on that
element. [The CSS cascade](CASCADE.md#inline-props) explains priority.

## Interactive states

```css
.save:active { opacity: 0.7; }
.save:disabled { opacity: 0.4; }
.field:focus-within { border-color: #136546; }
```

Use a pressable for `:active`, and put a `TextInput` inside the field for
`:focus-within`. On native, a `Switch` with `value={true}` matches `:checked`.
A field with `aria-invalid="true"` matches `:invalid`. On the web, use
attribute selectors for ARIA states on custom controls.

## Composite components

Use `contentContainerClassName` for the inside of a `ScrollView` and
`imageClassName` for the image inside an `ImageBackground`. A third-party
wrapper must forward the relevant props. See the
[Fabric target and composite prop reference](RN-LITE.md#targets-and-composite-props)
for the full list shared by both profiles.

## Fonts and images

Full and Lite can bundle local static TTF and OTF files with
[`@font-face`](RN-FULL.md#local-fonts). In Lite, use an `Image` component for a photo
and a solid background for its container. Full can also paint CSS gradients.
Check [asset limits](RN-FULL.md#current-boundaries) before using URL images.

# Targets and composite props in React Native

Both React Native profiles style stock Fabric views out of the box, expose composite `*ClassName` props, and let you register third-party Fabric views with `registerCssTarget`.

<!-- rn-imports -->

For Full, replace `@nucss/rn-lite` with `@nucss/rn` in the examples below.

<!-- /rn-imports -->

## Built-in and custom targets (`registerCssTarget`)

Every Fabric component takes `className` with no registration: a component that is not a target is styled as a `View` (layout, background, border, radius, opacity, transform, shadow). This covers native views of libraries, such as `react-native-safe-area-context`'s `SafeAreaView` and `expo-image`'s `Image`. Built-in targets add what a component does with CSS beyond that: React Native's core Fabric components (`View`, `Text`, `TextInput`, `Image`, `ScrollView`, `Switch`, `ActivityIndicator`), `RNSVGSvgView` (`color` for `currentColor`, `opacity`; its `width`, `height` and `opacity` attributes give way to CSS, as on an `<svg>` in a browser) and `LiquidGlassView`.

Register a third-party Fabric component, before or after startup, to map CSS onto its own props or to leave channels alone:

```ts
import { registerCssTarget } from '@nucss/rn-lite'

registerCssTarget(['MyIconView', 'MySymbolView'], {
  componentKind: 'symbol',
  props: {
    color: { prop: 'tintColor', respectInlineProp: true },
    fontSize: 'pointSize',
  },
  skipBackgroundColor: true,
})
```

Registrations made before native initialization are buffered and flushed automatically during bootstrap.

## Composite components and `*ClassName` props

On native, the JSX runtime and `withCss()` deliver `className` through `style` when a component forwards only selected props or splits them between hosts.

| Component | Where the class applies |
|---|---|
| `TouchableOpacity` | The `Animated.View` that handles opacity feedback |
| `TouchableHighlight` | The outer `View` that shows the underlay |
| `Modal` | The inner content `View` |
| `ActivityIndicator` | The outer `View`. The indicator inherits its `color` |
| `ImageBackground` | The outer `View`. Use `imageClassName` for the image |

For example, `<ActivityIndicator className="absolute inset-0 text-white" />` covers its containing block and centers a white indicator. The class travels with inline CSS variables and respects inline style priority. Other props such as `data-*` and motion handlers reach a host only if React Native forwards them.

`TouchableWithoutFeedback` and `TouchableNativeFeedback` clone their only child. Put the class on that child and the press handler and accessibility props on the touchable. React Native controls which props it supplies to the clone.

```tsx
<TouchableWithoutFeedback onPress={open} accessibilityRole="button" accessibilityLabel="Open">
  <View className="rounded-lg p-3">
    <Text>Open</Text>
  </View>
</TouchableWithoutFeedback>
```

On Android with a `refreshControl`, `ScrollView` keeps its class on the inner scroll view. React Native moves some inline layout properties to the outer refresh control. To size the outer box using CSS, style a parent `View`.

Built-in composite `*ClassName` props (native, web, and TypeScript declarations):

- `ImageBackground`: `className` (outer container) and `imageClassName` (inner `<Image>` while preserving `imageStyle` inline priority)
- `ScrollView` and `KeyboardAvoidingView`: `className` and `contentContainerClassName` (preserving `contentContainerStyle` inline priority). `KeyboardAvoidingView` renders its inner container only with `behavior="position"`.
- `FlatList` and `SectionList`: `contentContainerClassName`, `columnWrapperClassName` (`FlatList` when `numColumns > 1`), `ListHeaderComponentClassName`, and `ListFooterComponentClassName` (preserving inline style priority on each inner target)
- `SafeAreaView`, `RefreshControl`, `Switch`, `View`, `Text`, `TextInput`, `Image` and `Pressable` forward `className` to their native host.

On React Native `0.88+`, `VirtualizedListProps` is generated as a `type` alias, so `<FlatList>` and `<SectionList>` expose `ListHeaderComponentClassName` / `ListFooterComponentClassName` across all React Native versions while `<VirtualizedList>` inherits `className` and `contentContainerClassName` through `ScrollViewProps` (with standard `@react-native/typescript-config` where `skipLibCheck: true`).

## Centering modal content

React Native gives the modal content view `flex: 1`. With Tailwind, put the alignment classes directly on `Modal` to center a button in the available content area. System bars and the presentation style can change the size of that area. Padding on the parent that opens the modal stays outside the modal window.

```tsx
<Modal visible={open} transparent onRequestClose={close} className="items-center justify-center">
  <Pressable onPress={close}>
    <Text>Close</Text>
  </Pressable>
</Modal>
```

# Views of other packages

A NitroUI app can hold views that neither NitroUI nor nucss made: any class a package registers with NitroUI's
`registerView`, such as `nitro-ui-glass`'s `LiquidGlassView`, a map or a video player. This page says what CSS does
to such a view and how to style around it. NitroUI's own components follow the same rules
([components](COMPONENTS.md#what-css-does-to-nitrouis-own-components)).

## Rules that match it

Such a view is a box like any other, but it takes no `className` and no `data-*` or `aria-*` props. So no type, class
or attribute selector can name it. These still match it:

- `*`: the base sheet's `box-sizing`, an author's `* { … }`;
- structural pseudo-classes: `:first-child`, `:nth-child()`, `:empty`;
- combinators through its parents: `.toolbar > *`, `.card :first-child`.

A rule that matches the view styles it as any box: background, border, radius, shadow, opacity, transform. Inherited
styles reach NitroUI's own components as well: its `Text` takes the text styles its ancestors' CSS declares
([components](COMPONENTS.md#what-css-does-to-nitrouis-own-components)).

## Layout

The view's own box follows its `layout` prop, with NitroUI's semantics (flex, a column by default), even when a rule
matches it. A border from a rule takes room: `* { border: 4px solid }` and `layout={{ padding: 10 }}` put a child at
14, 14. Its children are placed by its `layout` prop and painted by their own CSS.

## Styling around it

Wrap the view in a `View` and style the wrapper:

```tsx
<View className="frame">
  <LiquidGlassView interactive layout={{ padding: 16 }} style={{ cornerRadius: 20 }}>
    <Text className="title">Glass</Text>
  </LiquidGlassView>
</View>
```

```css
.frame { padding: 8px; border: 1px solid #ffffff33; border-radius: 16px; }
```

When the package draws the view's look itself, keep broad rules (`* { … }`, `.list > *`) from matching it: a
background painted on a glass view's box covers the material. No setting excludes a view type from the rules that
match it; one is on the [roadmap](../ROADMAP.md#css).

## Opacity and glass on iOS

Keep `opacity` off a glass view and off every box around it. UIKit asks for an alpha of 1 on a `UIVisualEffectView`
and all of its superviews; otherwise the material "looks incorrect or doesn't show up at all". On iOS 27 a rule's
`opacity: 0.5` on a glass view doesn't apply: the view's layer reads 1, for a reason not known. Android applies it.

To fade or hide glass, use the glass view's own props (`effect="none"`, `animated`).

## How it is tested

The app's tests render `nitro-ui-glass`'s `LiquidGlassView` under matching rules on both platforms
(`bench/harness/glass.harness.tsx`).

# The CSS cascade

Why does the gate number stay orange in dark mode even though the last rule says `color: white`?
Follow one property on one element. React Native Full, Lite and NitroUI all use the same rules for
this example.

## Which color wins?

Render the [gate component](../README.md#a-gate-change) with and without its previous gate.

```tsx
<View className="gate">
  <Text>Gate D7</Text>
  {previous ? <Text className="previous">Was {previous}</Text> : null}
</View>
```

```css {6-8}
.gate {
  --accent: #b5410e;
  color: #172033;
}

.gate:has(.previous) {
  color: var(--accent);
}
.previous { opacity: 0.75; }

@media (prefers-color-scheme: dark) {
  .gate {
    --accent: #ffb36b;
    color: white;
  }
}
```

| Scheme | Only Gate D7 | Gate D7 and Was D12 |
|---|---|---|
| Light | `#172033` | `#b5410e` |
| Dark | `white` | `#ffb36b` |

1. **Match the rules.** In dark mode both `.gate` rules match. The later one wins their tie.
   Adding the previous label makes `.gate:has(.previous)` match the parent too.
2. **Compare specificity.** The class inside `:has()` contributes to specificity. Two classes
   beat one here, so the parent gets `color: var(--accent)` even though the dark rule comes last.
3. **Resolve the variable.** The dark rule still wins for `--accent`. The winning `color` declaration
   reads that value, so the result is `#ffb36b`.
4. **Follow inheritance.** Each label inherits the parent's color. The previous label draws at 75%
   opacity. Give it its own `color` and it uses that value instead. A declaration on the child
   never has to beat the parent's specificity.

## Class order and layers

Swapping `className="gate compact"` to `className="compact gate"` changes nothing. Both selectors
still match. To control priority across stylesheets, put the rules in layers.

```css
@layer components, utilities;

@layer utilities {
  .compact { padding: 4px; }
}
@layer components {
  .gate.compact { padding: 12px; }
}
```

The padding is **4px**. The first line puts `utilities` last in layer order. For normal declarations,
that layer wins even though the component selector is more specific and appears later in the file.

- Normal declarations outside layers beat normal declarations in a layer. This is why a plain
  `.gate` rule can override a [Tailwind utility](TAILWIND.md#platform-variants).
- Within the winning layer, compare specificity, then source order. The last declaration wins a tie.
- Add `!important` to both declarations and the padding becomes **12px**. Important declarations
  reverse layer priority. Important rules in a layer also beat unlayered important rules.

## Inline props

For a stationary view, a normal stylesheet declaration gives way to an explicit inline value for
that property. A matching `!important` declaration beats the inline value.

| App | Where to look |
|---|---|
| React Native Full and Lite | Check [inline style and direct props](RN-STYLING.md#stylesheet-loading-and-priority), including a text color or image tint passed by a wrapper. |
| NitroUI | Check [component props](COMPONENTS.md), including `layout`, `style` and `Text`'s `color`. |

If the gate changes color but one label stays white, start at that label. Check its props and
matching selectors before changing the parent. For a value that changes over time, check
[transitions and keyframes](MOTION.md) too.

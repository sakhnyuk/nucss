# How NuCSS works

When a flight changes gates, show the old gate beside the new one and highlight both.
With NuCSS, one CSS rule on the parent `View` handles the color in React Native and NitroUI.

<!-- gate-demo -->

React Native's built-in styles have no equivalent of `:has()`, and
[`Text` inherits styles only within a text subtree](https://reactnative.dev/docs/text#limited-style-inheritance).
To highlight both labels inside a `View`, you'd typically choose a color in JavaScript
and pass it to each `Text`.

In the [gate component](../README.md#a-gate-change), the only condition in JSX decides
whether to show the previous gate.

```tsx
<View className="gate">
  <Text>Gate D7</Text>
  {previous ? (
    <Text className="previous">Was {previous}</Text>
  ) : null}
</View>
```

The parent keeps `className="gate"`. When React adds “Was D12”, the selector
`.gate:has(.previous)` matches the parent. Both labels inherit its accent color.

<a id="build-the-stylesheet"></a>

## Compile the CSS

The component imports its rules with `import './gate.css'`. NuCSS compiles
`.gate:has(.previous)` at build time. The native engine decides when it matches at runtime.

Metro collects the CSS files your React Native app imports. The NitroUI bundler plugin
does the same for NitroUI. If you use [Tailwind](TAILWIND.md), it first generates CSS
from the utility classes in your source files.

The NuCSS compiler runs as WebAssembly in the build tools. It checks which declarations
your package supports. For example, it warns about `display: grid` in React Native Lite.
It then compiles the supported rules into binary data that travels in the JavaScript bundle.

## Update the view tree

At runtime, the native engine checks the compiled selectors against the current view tree.
Adding or removing the previous gate changes which rules match the parent. The
[cascade](CASCADE.md#which-color-wins) picks the winning `color` declaration. When
`color: var(--accent)` wins, the engine resolves `--accent` and passes the computed color
down to the labels. The app reuses the same compiled CSS for both states.

- **React Native.** In both Full and Lite, the JSX runtime records classes, attributes
  and inline style keys. During a Fabric commit, a native hook applies the rules to
  affected nodes in the shadow tree, React Native's description of the views it will display.
- **NitroUI.** Each view has a layout node. Components pass classes, attributes and states
  to the NuCSS layout provider, which updates affected nodes before layout.

If a JavaScript component needs the computed color, it can read it with a
[hook](JS-VALUES.md#hooks-and-packages).

## Lay out and paint

Layout determines the size and position of each label. Painting draws the text in the
inherited color. The two steps use different tools depending on your package.

| Package | Who computes the frames? | Who draws the result? |
|---|---|---|
| [React Native Full](RN-FULL.md#architecture) | Yoga handles the surrounding tree. A subtree that needs CSS Grid uses Taffy inside a measurable `CssView`. | React Native views, with native CSS painters for effects such as masks. |
| [React Native Lite](RN-LITE.md#architecture) | Yoga lays out the updated Fabric nodes. | Stock React Native views use the resulting props. |
| [NitroUI](internals/ARCHITECTURE.md#from-a-css-file-to-pixels) | The NuCSS layout provider runs Taffy. NitroUI sets the view frames. | Swift and Kotlin painters apply the engine's paint records. |

## Why a style can look different

If a rule looks right in the CSS file but the result surprises you, start with the symptom.

| Symptom | Check | Try |
|---|---|---|
| A hidden panel stays hidden in Lite at a wider breakpoint | Lite drops native `display: block`. The earlier `display: none` still applies. | Use `hidden md:flex` for a flex container. See [Lite troubleshooting](RN-LITE.md#troubleshooting). |
| One gate label stays the same color | A label with its own `color` uses that value. | Remove the child's color and [trace the winning rule](CASCADE.md#which-color-wins). |
| A circular clip works on iOS only | Full and NitroUI accept `clip-path`, but their Android painters skip it. Lite drops it during compilation. | Give a square view a half-width border radius for a circle. See [platform differences](PLATFORMS.md). |
| A separator looks heavier in NitroUI | The engine lacks the pixel ratio used by the hairline media queries. | Compare [hairline widths](NITRO-TAILWIND.md#hairline-borders) on the target device. |

See [where the compiler, runtime and painters live](internals/ARCHITECTURE.md#pieces) in the repository.

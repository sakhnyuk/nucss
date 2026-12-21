# How NuCSS works

NuCSS compiles CSS files into binary rules when you build your app. On the device,
a native Rust engine matches those rules against the views React renders. The
result tells the framework how to lay out and draw each view.

<!-- css-pipeline -->

<a id="build-the-stylesheet"></a>

## Compile the CSS

Import a CSS file in a component or in your app entry point.

```tsx
import './app.css'
```

The bundler collects CSS imports. If you use [Tailwind](TAILWIND.md), its compiler
first generates CSS from the utility classes in your source files.

The Rust compiler runs as WebAssembly in the build tools. It parses the CSS and checks
each declaration against your package. Invalid CSS stops the build. For a valid but
unsupported declaration, such as `display: grid` in React Native Lite, the compiler
warns and drops that declaration.

The JavaScript bundle carries the compiled rules as binary data. When the app starts,
it loads those rules into the native engine. The engine can read the selectors and
declarations directly, without parsing the CSS text on the device.

<a id="connect-jsx-to-native-views"></a>

## Run the native engine

The app supplies two inputs to the engine. The compiled rules describe what to look
for. The current view tree supplies the classes, attributes, interaction states and
relationships between views. A selector can depend on a sibling, a child or an ancestor.

The engine resolves styles against this tree. The framework determines when that
happens and how the result reaches the screen.

- [React Native](RN-HOW-IT-WORKS.md) calls NuCSS during a Fabric commit. The engine
  styles affected nodes in the tree that React Native is about to display.
- [NitroUI](NITRO-HOW-IT-WORKS.md) uses NuCSS as its layout engine. NuCSS resolves
  styles and computes frames for the entire view tree.

## Match selectors and apply the cascade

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

The parent keeps `className="gate"` throughout. The engine works out the color in three steps.

1. **Match.** When React adds “Was D12”, the parent gains a child with the class
   `previous`. Now both `.gate` and `.gate:has(.previous)` match the parent.
2. **Cascade.** In [the gate CSS](CASCADE.md#which-color-wins), the more specific rule
   wins. The engine resolves `color: var(--accent)` using the parent's value of `--accent`.
3. **Inherit.** Neither label declares a color, so both inherit the parent's computed
   color. A label with its own `color` would use that value instead.

If JavaScript also needs the computed value, a component can read it with a
[hook](JS-VALUES.md#hooks-and-packages).

## Lay out and paint

Layout determines the size and position of each view. Painting draws the text, backgrounds
and other effects. For the gate, the gap between the labels affects their positions.
The accent color affects how the letters look.

In [React Native](RN-HOW-IT-WORKS.md#lay-out-with-yoga), Yoga handles the surrounding
layout. In [NitroUI](NITRO-HOW-IT-WORKS.md#compute-frames-with-taffy), NuCSS uses
Taffy to lay out the whole tree.

## Update the view tree

Suppose React renders the gate again. NuCSS reuses the compiled rules. What the engine
needs to check depends on what changed.

- **A class changes.** If the parent gains `delayed`, rules such as `.gate.delayed`
  can start matching. A new inherited color can also affect the labels.
- **A child appears.** Inserting “Was D12” makes the engine check the parent again.
  The existing “Gate D7” label changes color even though its own props stayed the same.
  Removing the child makes `:has(.previous)` stop matching.
- **The theme changes.** A [color scheme query](JS-VALUES.md#hooks-and-packages)
  can change `--accent`. Both labels pick up the new value while the selector still matches.

Editing `gate.css` itself takes a different path. During development, Hot CSS reload compiles
the updated CSS and sends the new rules to the running app.

## Why a style can look different

If a rule looks right in the CSS file but the result surprises you, start with the symptom.

| Symptom | Check | Try |
|---|---|---|
| A hidden panel stays hidden in Lite at a wider breakpoint | Lite drops native `display: block`. The earlier `display: none` still applies. | Use `hidden md:flex` for a flex container. See [Lite troubleshooting](RN-LITE.md#troubleshooting). |
| One gate label stays the same color | A label with its own `color` uses that value. | Remove the child's color and [trace the winning rule](CASCADE.md#which-color-wins). |
| A circular clip works on iOS only | Full and NitroUI accept `clip-path`, but their Android painters skip it. Lite drops it during compilation. | Give a square view a half-width border radius for a circle. See [platform differences](PLATFORMS.md). |
| A separator looks heavier in NitroUI | The engine lacks the pixel ratio used by the hairline media queries. | Compare [hairline widths](NITRO-TAILWIND.md#hairline-borders) on the target device. |

For the implementation, follow the [React Native commit hook](internals/RN-ARCHITECTURE.md)
or the [NitroUI layout provider](internals/ARCHITECTURE.md#from-a-css-file-to-pixels).

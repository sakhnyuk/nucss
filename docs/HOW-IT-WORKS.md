# How NuCSS works

NuCSS compiles your CSS at build time. On the device, a native Rust engine matches
those rules against the views React renders. Follow `gate.css` from the first render
of “Gate D7” to the moment React adds “Was D12”.

<!-- css-pipeline -->

<a id="build-the-stylesheet"></a>

## Compile the CSS

The path starts with an import in your component.

```tsx
import './gate.css'
```

Metro collects the CSS files your React Native app imports. The NitroUI bundler plugin
does the same for NitroUI. If you use [Tailwind](TAILWIND.md), it first generates CSS
from the utility classes in your source files.

The Rust compiler runs as WebAssembly in the build tools. It parses the CSS and checks
each declaration against your package. Invalid CSS stops the build. For a valid but
unsupported declaration, such as `display: grid` in React Native Lite, the compiler
warns and drops that declaration.

The JavaScript bundle carries the compiled rules as binary data. When the app starts,
it loads those rules into the native engine. The engine can read the selectors and
declarations directly, without parsing the CSS text on the device.

## Connect JSX to native views

The engine also needs the view tree. A selector can depend on a parent, a sibling
or a child, so the string `"gate"` alone can't tell the engine which rules apply.

**React Native.** With the default Metro setup, `withNucss()` routes app JSX through
the NuCSS JSX runtime. It captures `className`, attributes and inline style keys. NuCSS
associates that information with nodes in Fabric's shadow tree, React Native's description
of the views it will display. When Fabric commits a new tree, a C++ hook calls the Rust
engine and writes the resulting values into native props. For example, a CSS `color`
can become the foreground color of a React Native text node.

Lite keeps React Native's standard `View`. In Full, the JSX runtime substitutes a
`CssView` for `View` so the engine can also request CSS layout and painting when needed.
See [how the JSX runtime handles CSS props](RN-STYLING.md#stylesheet-loading-and-priority).

**NitroUI.** Each native view has a layout node. Components from `@nucss/nitro-ui`
pass classes, attributes and interaction states to that node. NuCSS runs as the
[layout provider](GETTING-STARTED.md) and resolves styles before computing the frames
that NitroUI assigns to the views.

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

| Package | Who computes the frames? | Who draws the result? |
|---|---|---|
| [React Native Full](RN-FULL.md#architecture) | Yoga handles the surrounding tree. A subtree that needs CSS Grid uses Taffy inside a measurable `CssView`. | React Native views, with native CSS painters for effects such as masks. |
| [React Native Lite](RN-LITE.md#architecture) | Yoga lays out the updated Fabric nodes. | Stock React Native views use the resulting props. |
| [NitroUI](internals/ARCHITECTURE.md#from-a-css-file-to-pixels) | The NuCSS layout provider runs Taffy. NitroUI sets the view frames. | Swift and Kotlin painters apply the engine's paint records. |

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

NuCSS tracks which parts of the tree need work. The Fabric hook can skip unchanged
subtrees. The NitroUI layout provider checks nodes marked for an update before layout.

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

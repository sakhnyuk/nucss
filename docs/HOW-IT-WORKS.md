# How NuCSS works

When a flight changes gates, React adds a label for the old gate. The new label makes
`.gate:has(.previous)` match. Both labels change color even though the parent's `className`
stays the same. The compiler prepares the rule when you build the app. The native engine
decides when it matches.

## Build the stylesheet

Import the stylesheet from your app. Metro collects the CSS imports for React Native.
The NitroUI bundler plugin collects them for NitroUI. If you use [Tailwind](TAILWIND.md),
its compiler first generates CSS from the classes it finds in your source files.

The Rust compiler runs as WebAssembly in the build tools. It checks the CSS against the chosen
package and produces a binary stylesheet that travels in the JS bundle. This is where you can
get a warning about a Grid declaration in Lite, before a single view appears.

## Update the view tree

The app loads the compiled sheet. The engine needs the tree as well as the class names.
A parent selector depends on its children, and an inherited color depends on its ancestors.

- **React Native Full and Lite.** The JSX runtime records classes, attributes and inline style
  keys. During a Fabric commit, a native hook applies the stylesheet to affected nodes in
  React Native's shadow tree, the description of the views Fabric is about to display.
- **NitroUI.** Each view has a layout node. The components pass classes, attributes and states
  to the NuCSS layout provider. It updates affected nodes before layout.

When React inserts the previous gate, the engine checks the parent again. The [cascade](CASCADE.md)
selects the color, resolves `var(--accent)` and passes the result to both labels through inheritance.
The app can do this without compiling another stylesheet or reading the color into React state.
Use a [hook](JS-VALUES.md#hooks-and-packages) if a JS component needs the computed value.

## Lay out and paint

| Package | Who computes the frames? | Who draws the result? |
|---|---|---|
| [React Native Full](RN-FULL.md#architecture) | Yoga handles the surrounding tree. A subtree that needs CSS Grid uses Taffy inside a measurable `CssView`. | React Native views, with native CSS painters for effects such as masks. |
| [React Native Lite](RN-LITE.md#architecture) | Yoga lays out the updated Fabric nodes. | Stock React Native views use the resulting props. |
| [NitroUI](internals/ARCHITECTURE.md#from-a-css-file-to-pixels) | The NuCSS layout provider runs Taffy. NitroUI sets the view frames. | Swift and Kotlin painters apply the engine's paint records. |

## Why a style can look different

Check each stage separately when a declaration looks right in the source but the screen differs.

| Symptom | Check | Try |
|---|---|---|
| A hidden panel stays hidden in Lite at a wider breakpoint | Lite drops native `display: block`. The earlier `display: none` still applies. | Use `hidden md:flex` for a flex container. See [Lite troubleshooting](RN-LITE.md#troubleshooting). |
| A gate label ignores a parent color | A value on the child can replace the inherited color. | Remove the child's color and [trace the winning rule](CASCADE.md#which-color-wins). |
| A circular clip works on iOS only | Full and NitroUI accept `clip-path`, but their Android painters skip it. Lite drops it during compilation. | Give a square view a half-width border radius for a circle. See [platform differences](PLATFORMS.md). |
| A separator looks heavier in NitroUI | The engine lacks the pixel ratio used by the hairline media queries. | Compare [hairline widths](NITRO-TAILWIND.md#hairline-borders) on the target device. |

For the implementation, follow the [compiler, runtime and painter source map](internals/ARCHITECTURE.md#pieces).

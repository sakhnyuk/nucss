# Architecture

The Rust compiler runs at build time. The host determines how the stylesheet enters the app,
which views receive styles and who lays them out. Each native app uses one runtime.

## React Native Fabric

Metro uses [Shared](../../packages/rn-shared/) to compile CSS for the selected profile. Both profiles use
[`nucss-rn`](../../crates/nucss-rn/) and the [Fabric commit hook](../../native/rn-cpp/) to apply styles
to the shadow tree. Neither requires a NitroUI checkout.

- [Lite](../RN-LITE.md) uses stock React Native views and Yoga. The compiler warns about declarations
  that require Full, such as Grid layout.
- [Full](../RN-FULL.md) adds `CssViewShadowNode`. Subtrees that need CSS layout use Taffy.
  Yoga handles the surrounding tree. Full shares its [native painters](../../native/paint/) with NitroUI.
  Both Fabric profiles use React Native text.

See [React Native Fabric internals](RN-ARCHITECTURE.md) for the commit-hook pipeline, `CssViewShadowNode` traits, Taffy islands, and release benchmarks.

## From a `.css` file to pixels

The following path describes the NitroUI bundler and layout provider.

```
 BUILD (Bun, on the developer's machine)

   *.css ──▶ bundler plugin ──▶ compiler (Rust as WebAssembly) ──▶ one binary stylesheet in the JS bundle     (1)

 APP (everything below runs on the UI thread)

   JS bundle ──▶ the stylesheet ───────────────────────────┐                                          (2)
                                                           │
   React ──▶ NitroUI renderer ──▶ views ───────────────────┤ class names, attributes, states          (3)
                                    │ one layout node each │
                                    │                      │
                 NitroUI's contract │ (NL…)                │ nucss's functions (nuc_…)
                                    ▼                      ▼
                 engine (Rust):   match ──▶ variables ──▶ cascade ──▶ layout (Taffy)                  (4)
                                    │                              │
                             frames │                              │ paint and motion records
                                    ▼                              ▼
                 NitroUI sets each view's frame        painter (Swift / Kotlin) styles the view       (5)
```

1. **Build.** The bundler plugin compiles every `.css` file the app imports, in one call, into one binary stylesheet
   inside the JS bundle. No CSS text is parsed in the app.
2. **Start.** The stylesheet's module runs before the first render and hands the bytes to the engine.
3. **Render.** NitroUI's renderer creates the views. The engine is the app's layout provider, so it creates each
   view's layout node. nucss's components tell it the node's element, class names, attributes and states.
4. **Style and layout.** Before every layout the engine restyles the nodes marked for it: it finds the matching
   rules, resolves custom properties and applies the cascade. Taffy then lays the tree out.
5. **Output.** NitroUI sets the frames on the views. Everything visual (colors, borders, shadows, transforms,
   transitions) reaches the painter as a buffer of records per view. Because a native view's drawing area is its border
   box, `crates/css-paint` sends `mask-clip: no-clip` with the border-box clip code (`Layer::CLIP_BORDER`).

A view that has no `className` and that no rule matches is laid out as NitroUI's `layout` prop says: the engine
changes nothing CSS does not declare.

## Pieces

| Piece | Where |
|---|---|
| Bundler plugin | `packages/nitro-ui/bundler` ([CSS loading](../CSS-LOADING.md)) |
| Compiler: stylesheet text to the compiled sheet, with errors and warnings | `crates/css-compiler`; as WebAssembly `crates/nuc-css-wasm`; as a CLI `crates/nuc-css` |
| The compiled sheet's types and the codes the painters switch on | `crates/css-schema` |
| Rule index, selectors, media conditions | `crates/css-match` |
| Custom properties and `var()` | `crates/css-vars` |
| Declarations to layout styles | `crates/css-values` |
| The visual half of a computed style, and the value buffer the painters read | `crates/css-paint` |
| Transitions and animations: easing and state | `crates/css-motion` |
| The engine: NitroUI's provider contract, the node tree, the cascade, layout | `crates/nucss-engine` |
| Shared container queries, containment and pixel rounding | [`crates/css-layout`](../../crates/css-layout/) (Full and NitroUI) |
| Layout algorithms | `vendor/taffy`, a [fork](../../vendor/taffy/FORK.md) of Taffy |
| Components and the JS runtime | `packages/nitro-ui/src` |
| Shared painters and motion players | [`native/paint`](../../native/paint/), [synced into NitroUI and Full](../../CONTRIBUTING.md#shared-native-sources) |
| The bundled provider NitroUI loads | `packages/nitro-ui/layout` |
| Fabric runtime and shared C++ | [`crates/nucss-rn`](../../crates/nucss-rn/), [`native/rn-cpp`](../../native/rn-cpp/) |
| Fabric packages | [Full](../../packages/rn/), [Lite](../../packages/rn-lite/), [Shared](../../packages/rn-shared/) (Metro, Expo, web and Jest) |
| Tailwind integration | [`packages/tailwind`](../../packages/tailwind/) (Metro and NitroUI bundler) |
| Test tools: a benchmark without a screen, and the paint records as JSON | `crates/nuc-bench`, `crates/nuc-paint-dump` |

## What crosses the C interface

| Direction | Functions | What |
|---|---|---|
| Into the engine | NitroUI's layout provider contract (`NL…`) | nodes and the tree, NitroUI's flex properties, measure callbacks, solve |
| Into the engine | nucss's additions (`nuc_…`) | the stylesheet; a node's element, class names, attributes, states and inline styles; the environment (window, safe area, color scheme, text size) |
| Out of the engine | NitroUI's frame callbacks | frames |
| Out of the engine | callbacks set through `nuc_…` | per view, a buffer of paint and motion records for the painter; values that JS reads back ([JS values](../JS-VALUES.md)) |

The engine links the compiler's value grammar only, to read a declaration again after `var()` substitution.

## Where it touches NitroUI

In four places: the layout provider contract, `registerView`, a view's native view and layout node, and the bundler's
plugin hook. The files on both sides, and everything used beyond those four, are in [NitroUI](NITRO-UI.md).

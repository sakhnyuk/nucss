# How NuCSS works in React Native

NuCSS plugs into Fabric, React Native's renderer. When React commits a new view tree,
NuCSS applies CSS to the affected nodes before Fabric mounts the result. Yoga continues
to lay out the surrounding screen.

<!-- css-pipeline -->

## Compile CSS in Metro

With [Metro configured](RN-SETUP-OPTIONS.md), importing `./notice.css` adds the file to
the app's CSS inputs. Metro collects reachable CSS imports, and the WebAssembly compiler
builds one set of binary rules for Full or Lite. The app registers those rules with the
native engine at startup.

## Capture JSX props

The default Metro setup routes app JSX through the NuCSS JSX runtime. When it sees
`<View className="notice">`, NuCSS records the class, relevant attributes and the keys
of inline styles. It associates this information with the corresponding node in Fabric's
**shadow tree**, the description of the views React Native is about to display.

In Lite, `View` stays a stock React Native view. In Full, the JSX runtime substitutes
a `CssView` that can participate in CSS layout and painting. In both profiles, a
[custom component](RN-STYLING.md) must forward `className` to the view you want to style.

## Apply CSS during a Fabric commit

A C++ commit hook checks which parts of the tree changed. The native Rust engine
[matches selectors and applies the cascade](HOW-IT-WORKS.md#match-selectors-and-apply-the-cascade).
The hook writes the results into updated Fabric nodes. For a notice with
`padding: 12px` and `color: #b5410e`, the parent gets padding and a child `Text`
without its own color gets the inherited foreground color.

If the class changes, the hook can reuse unchanged subtrees. Changes that affect a
parent selector or an inherited value can also require work outside the changed node.

## Lay out with Yoga

Lite uses Yoga for the entire layout and draws with standard React Native views.
Full also leaves compatible layouts with Yoga. A simple flex row can use this path
in either profile. The compiler warns and drops declarations that Lite cannot support,
such as `display: grid`.

## Hand a subtree to Taffy

In Full, a container that needs CSS Grid can use Taffy. Yoga sees the outer
`CssView` as one measurable item. Taffy computes the layout inside it and can ask
React Native to measure native children such as text. Yoga uses the resulting size
to position the subtree alongside the rest of the screen.

Full also provides native painters for effects such as masks and gradients. A view
can use these painters while Yoga still handles its layout.

Compare [Full and Lite](RN-OVERVIEW.md#full-vs-lite) or follow the
[Fabric implementation](internals/RN-ARCHITECTURE.md).

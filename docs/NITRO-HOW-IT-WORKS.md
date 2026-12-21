# How NuCSS works in NitroUI

Setting `layoutEngine` to `@nucss/nitro-ui/layout` in `app.json` replaces NitroUI's
default layout engine. NuCSS computes layout for the whole tree. NitroUI still creates
native views, measures their content and applies the frames that NuCSS returns.

<!-- css-pipeline -->

## Bundle CSS

The [bundler plugin](CSS-LOADING.md) follows CSS imports from the app entry point,
registers referenced fonts and images, and compiles the CSS into binary rules.
The generated module loads the rules into the native engine before the first render.

## Connect views to layout nodes

NitroUI gives each view a layout node. When React renders
`<View className="notice">`, the [NuCSS component](COMPONENTS.md) passes the class to
that node. It also forwards attributes and interaction states so selectors can react
to changes such as a press.

## Resolve styles in the layout provider

NitroUI asks its layout provider to lay out the tree. NuCSS checks nodes marked for an
update, [matches selectors and applies the cascade](HOW-IT-WORKS.md#match-selectors-and-apply-the-cascade).
A change to a parent's color can affect text several levels below it. A change to its
padding can change the space available to its children.

## Compute frames with Taffy

The provider runs Taffy across the tree. For example, a Grid container can give a
text label a narrower column. Taffy uses the label's measured size at that width to
compute the row height and the positions of the views below it.

Native content can also change outside React. A self-sizing text input can invalidate
its layout, prompting the provider to compute new frames with the current viewport.

## Apply frames and paint

NitroUI assigns each view its position and size. The engine also produces paint
records for effects such as backgrounds, borders and masks. Native painters in
Swift on iOS and Kotlin on Android apply those records to the views.

See [layout examples](LAYOUT.md), [how to configure the provider](GETTING-STARTED.md)
or the [native layout contract](internals/NITRO-UI.md#contact-points).

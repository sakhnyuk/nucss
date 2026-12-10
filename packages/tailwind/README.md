# @nucss/tailwind

Tailwind CSS 4 for NitroUI (`@nucss/core`) and React Native Fabric (`@nucss/rn-lite`) apps. Tailwind's own compiler finds the classes in your TSX and writes their CSS, and
[nucss](https://github.com/sakhnyuk/nucss) runs that CSS as written.

```tsx
<View className="flex flex-row items-center gap-3 rounded-2xl bg-white p-4 shadow-sm dark:bg-zinc-900 ios:pt-6">
  <Text className="text-base font-semibold text-zinc-900 dark:text-white">Hello</Text>
</View>
```

## Setup

1. Install it beside `@nucss/core` and `@nucss/layout`, with Tailwind at exactly this version:

   ```sh
   bun add @nucss/core @nucss/layout @nucss/tailwind tailwindcss@4.3.5
   # npm: npm install --save-exact @nucss/core @nucss/layout @nucss/tailwind tailwindcss@4.3.5
   ```

2. In `app.json`, list its plugin in place of `@nucss/core/bundler`, and restart the dev server:

   ```json
   {
     "layoutEngine": "@nucss/layout",
     "bundler": { "plugins": ["@nucss/tailwind/bundler"] }
   }
   ```

3. Write one stylesheet and import it once, before the app's first render:

   ```css
   /* src/app.css */
   @import "@nucss/tailwind";
   ```

   ```tsx
   import './app.css'
   import { Text, View } from '@nucss/core'
   ```

With the dev server running, a class added in a TSX file is on screen when the file is saved, without a reload.

With `@nucss/rn-lite` on stock React Native Fabric, install `@nucss/tailwind` and `tailwindcss@4.3.5` beside `@nucss/rn-lite` and wrap `metro.config.js` with `withNucss` from `@nucss/rn-lite/metro` ([setup](https://github.com/sakhnyuk/nucss/blob/main/docs/RN-LITE.md)).

## What the import is

`@import "@nucss/tailwind";` is Tailwind's own entry with one difference: no preflight.

| Layer | Tailwind's `@import "tailwindcss"` | `@import "@nucss/tailwind"` |
|---|---|---|
| `theme` | `tailwindcss/theme.css` | the same |
| `base` | `tailwindcss/preflight.css`, a reset of a browser's default styles | `@nucss/core/base.css`: `box-sizing: border-box` |
| `utilities` | `tailwindcss/utilities.css` | the same |
| | | `variants.css`: the `ios:`, `android:`, `native:` and `web:` variants |
| | | `roles.css`: the platform's color and text style roles as theme entries |
| | | `hairline.css`: `border-hairline` and its sides |

A native view has no default margins, list bullets or form chrome to reset.

`@import "tailwindcss";` also works, with preflight: its universal rule (`border-box`, no margin or padding,
`border: 0 solid`) applies to every view, and its rules for HTML elements select nothing. Add
`@import "@nucss/tailwind/variants.css";` beside it for the platform variants.

Everything else is configured in CSS as Tailwind documents: `@theme`, `@utility`, `@custom-variant`, `@apply`,
`@plugin`, `@config`, `@source`. The plugin takes no options.

## On the web, with react-native-web

For an app that also runs on the web (Expo web with `@nucss/rn-lite`), import this in place of `@nucss/tailwind`:

```css
@import "@nucss/tailwind/react-native-web.css";
```

react-native-web gives every `View` and `Text` its own reset as unlayered CSS: no padding or margin, a transparent
background, the font and color of text. A rule outside any `@layer` beats every rule in one, whatever its
specificity, so in a browser those resets beat the utilities in `@layer utilities`: `p-4` or `bg-white` does
nothing on a `View`. This import keeps the theme in `@layer theme`, gates Tailwind's preflight in `@layer base`
behind `(platform: web)` (which `@nucss/rn-lite`'s Metro plugin unwraps for the browser) while applying
`@nucss/core/base.css` (`box-sizing: border-box`) on iOS and Android like `@nucss/tailwind`, and leaves the
utilities unlayered so they follow the cascade by specificity and order and win where their stylesheet comes after
react-native-web's, as it does in Expo's dev server. It brings the platform variants and the role classes
(`text-label`, `bg-background`) too. `source()` on it scopes the scan as on `@import "@nucss/tailwind"`.

## Hairline borders

`border-hairline` is a border one device pixel wide, as React Native's `StyleSheet.hairlineWidth`: 1px on a 1x
screen, 0.5px on 2x, a third of a pixel from 3x up. Its sides are `border-t-hairline`, `border-r-hairline`,
`border-b-hairline`, `border-l-hairline`, `border-x-hairline`, `border-y-hairline`, `border-s-hairline` and
`border-e-hairline`. The style is the one `border-dashed` and its siblings set, or `solid`; the color is
`border-*`'s.

They are `@media (min-resolution: 2dppx)` and `(min-resolution: 3dppx)` queries. `@nucss/rn-lite` answers them from
the device pixel ratio on iOS and Android, and the browser does on the web. NitroUI's engine does not have the ratio:
there the border is 1px, with a warning.

## Which files are scanned

Tailwind's automatic source detection, from the app's folder: every file except those ignored by `.gitignore`,
those in `node_modules`, stylesheets and binaries. Narrow or widen it as in Tailwind:

```css
@import "@nucss/tailwind" source("../src");   /* only this folder */
@source "../node_modules/my-ui-kit";                /* and a package's components */
@source not "../docs";                               /* but not the notes */
```

Every scanned file counts, Markdown included: a note that shows a class (or Tailwind 3 syntax, `bg-[--x]`) gives it
CSS. Scoping the scan to the app's sources with `source()` keeps notes, agent skills and fixtures out of the
stylesheet.

A class removed from a file leaves the stylesheet at the next save. Tailwind's own dev plugins keep it until the
dev server restarts.

## Variants

| Variant | In nucss |
|---|---|
| `dark:` | the system's color scheme (`prefers-color-scheme`), followed live |
| `sm:` `md:` `lg:` …, `max-md:`, `min-[420px]:` | the window's width |
| `@md:` … | container queries (`@container` on an ancestor) |
| `active:` | while the view is pressed |
| `focus:` `focus-visible:` `focus-within:` | a focused `TextInput`, or one inside |
| `disabled:` `enabled:` `read-only:` | a `View` or `TextInput` with `disabled`, a `TextInput` that is `readOnly` |
| `checked:` `invalid:` | compile and never apply: no component of `@nucss/core` sets these states |
| `group-*:` `peer-*:` `has-[…]:` `not-*:` `in-*:` | as selectors, as written |
| `first:` `last:` `odd:` `even:` `only:` `empty:` `nth-*:` `*:` `**:` | as selectors |
| `portrait:` `landscape:` `motion-safe:` `motion-reduce:` | the window's shape; the system's Reduce Motion |
| `contrast-more:` `contrast-less:` | `contrast-more:` follows Increase Contrast on iOS; on Android, and for `contrast-less:`, never applies |
| `ios:` `android:` `native:` `web:` | the platform the app runs on; `native:` is iOS or Android. On web, `@nucss/rn-lite`'s Metro plugin resolves them, so the page needs no class |
| `hover:` | never on a touch screen: Tailwind writes it inside `@media (hover: hover)`, as on the mobile web. Use `active:` |
| `data-*:` `aria-*:` `inert:` | the components' `data-*` / `aria-*` props and `inert` |
| `rtl:` `ltr:` | HTML directionality from `dir="rtl"` / `dir="ltr"` / `dir="auto"` and `documentElement.dir` (`:dir(rtl)` / `:dir(ltr)`) |
| `before:` `after:` `marker:` `file:` `backdrop:` `print:` `visited:` `open:` … | compile and select nothing: a native screen has nothing they could select |

## What works

A utility works when its CSS does. Every class of Tailwind's list is compiled, laid out and painted in Chrome and in
nucss's engine, and compared by value:
[the parity table](https://github.com/sakhnyuk/nucss/blob/main/docs/TAILWIND-PARITY.md). How it works and what is
missing: [Tailwind CSS on nucss](https://github.com/sakhnyuk/nucss/blob/main/docs/TAILWIND.md).

- A class whose CSS has no meaning on a native screen (`float-left`, `cursor-pointer`, `table-cell`) or is not
  supported is a warning in the dev server's terminal and has no effect. The build succeeds.
- A class from a scanned file whose CSS is not CSS, such as a mistyped arbitrary value (`w-[12ppx]`) or Tailwind 3
  syntax in a note (`bg-[--x]`): with `@nucss/rn-lite`, a warning that names the class and where it was found, and
  the class is left out of the stylesheet; with `@nucss/core`, a build error that names the class.
- CSS the app writes that is not CSS (in the stylesheet, an `@utility`, the theme, an `@apply`) is a build error.

With `@nucss/rn-lite`, which lays out with Yoga, `block`, `inline-block`, `inline-flex`, `inline` and `flow-root` are
web-only: a native view is always a flex container, so iOS and Android drop them with a warning. Show a view hidden
with `hidden` through `flex`: `hidden md:flex`. Flow layout is planned for a separate library, not for
`@nucss/rn-lite`.

## Versions

Tailwind CSS 4.3.5 exactly. `@nucss/tailwind` brings `@tailwindcss/node` and `@tailwindcss/oxide` at that version,
the app installs `tailwindcss` at it, and the plugin stops with a message when they differ. It uses the same entry as
Tailwind's Vite plugin: `compile` of `@tailwindcss/node`, `Scanner` of `@tailwindcss/oxide`.

Not supported: Tailwind 3, and NativeWind's or Uniwind's own class names and APIs. Nothing rewrites `className` at
build time: the class names in the stylesheet are the ones in the TSX.

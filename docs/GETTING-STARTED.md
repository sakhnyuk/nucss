# Getting started

Adding nucss to a NitroUI app. For a new app from nothing, see [Install in the README](../README.md#install).

## Install

nucss is built for NitroUI `~0.6.1`; apps run on iOS 16.0 and Android API 26 and up. No Rust toolchain.

If the app already uses separate NuCSS packages, follow the [migration guide](MIGRATING-NITRO-UI.md).
For a NitroUI SDK upgrade, update the SDK packages together. Replace `createListDataSource<T>()` with
`new ListDataSource<T>()` from `nitro-ui-renderer` and remove `scaleZ` from NitroUI style props. CSS
`transform: scaleZ(...)` still works.

```sh
bun add @nucss/nitro-ui
# or
npm install @nucss/nitro-ui
```

The package contains the components, compiler and layout engine. Merge these settings into `app.json`,
keeping the existing modules and other plugins. The `/layout` path selects the bundled engine.

```json
{
  "modules": ["Modules/*", "node_modules/@nucss/nitro-ui"],
  "layoutEngine": "@nucss/nitro-ui/layout",
  "bundler": { "plugins": ["@nucss/nitro-ui/bundler"] }
}
```

Run `bun run nitro-ui prepare` (npm users run `npx nitro-ui prepare`) and build the app again. After any change to `app.json`, restart the dev server. A
build that stops names the reason: [troubleshooting](TROUBLESHOOTING.md#the-app-does-not-build).

## Write CSS

Import `.css` files and use nucss's components, which take `className`:

```tsx
import { Image, ScrollView, Text, TextInput, View } from '@nucss/nitro-ui'
import '@nucss/nitro-ui/base.css'
import './app.css'

export function Card() {
  return (
    <View className="card">
      <Text className="title">Hello</Text>
    </View>
  )
}
```

- `base.css` is optional. It makes every box `border-box`, as in React Native and Tailwind's preflight. Without it
  a box is CSS's `content-box`.
- Type selectors are the component names: `View`, `Text`, `ScrollView`, `Image`, `TextInput`.
- Every `.css` file the app imports is compiled into one stylesheet, in the order the imports run.
- With the dev server running, saving a `.css` file changes the app without a reload; component state and scroll
  positions stay.
- TypeScript: the declaration for `import './app.css'` comes with `@nucss/nitro-ui`. A project that never imports
  `@nucss/nitro-ui` itself adds `/// <reference types="@nucss/nitro-ui/css" />` to one of its files.

Loading, `@import`, images and errors: [how CSS reaches the app](CSS-LOADING.md).

## Next

- [From React Native](FROM-REACT-NATIVE.md): the defaults differ.
- [Layout](LAYOUT.md), [selectors and states](SELECTORS.md), [motion](MOTION.md).
- [Values in JS and theming](JS-VALUES.md).
- [Images and fonts](FONTS-AND-IMAGES.md), [nested text](TEXT.md), [scrolling](SCROLL.md).
- [Tailwind CSS](TAILWIND.md).
- [CSS support](CSS-SUPPORT.md) and [troubleshooting](TROUBLESHOOTING.md).

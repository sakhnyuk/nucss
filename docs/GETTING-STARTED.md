# Getting started

Adding nucss to a NitroUI app. For a new app from nothing, see [Install in the README](../README.md#install).

## Install

nucss is built for NitroUI `~0.6.1`; apps run on iOS 16.0 and Android API 26 and up. No Rust toolchain.

For an existing app, update the NitroUI SDK packages together. Replace `createListDataSource<T>()` with
`new ListDataSource<T>()` from `nitro-ui-renderer` and remove `scaleZ` from NitroUI style props. CSS
`transform: scaleZ(...)` still works. Rebuild the native app so Hermes and the layout provider match the SDK.

```sh
bun add @nucss/core @nucss/layout     # npm: npm install @nucss/core @nucss/layout
```

`@nucss/core` has the components and the CSS loader. `@nucss/layout` is the layout engine NitroUI loads: NitroUI
looks for it among the app's own packages, so both are named.

In `app.json`, select the layout engine and add the bundler plugin:

```json
{
  "layoutEngine": "@nucss/layout",
  "bundler": { "plugins": ["@nucss/core/bundler"] }
}
```

Run `bun run nitro-ui prepare` and build the app again. After any change to `app.json`, restart the dev server. A
build that stops names the reason: [troubleshooting](TROUBLESHOOTING.md#the-app-does-not-build).

## Write CSS

Import `.css` files and use nucss's components, which take `className`:

```tsx
import { Image, ScrollView, Text, TextInput, View } from '@nucss/core'
import '@nucss/core/base.css'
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
- TypeScript: the declaration for `import './app.css'` comes with `@nucss/core`. A project that never imports
  `@nucss/core` itself adds `/// <reference types="@nucss/core/css" />` to one of its files.

Loading, `@import`, images and errors: [how CSS reaches the app](CSS-LOADING.md).

## Next

- [From React Native](FROM-REACT-NATIVE.md): the defaults differ.
- [Layout](LAYOUT.md), [selectors and states](SELECTORS.md), [motion](MOTION.md).
- [Values in JS and theming](JS-VALUES.md).
- [Images and fonts](FONTS-AND-IMAGES.md), [nested text](TEXT.md), [scrolling](SCROLL.md).
- [Tailwind CSS](TAILWIND.md).
- [CSS support](CSS-SUPPORT.md) and [troubleshooting](TROUBLESHOOTING.md).

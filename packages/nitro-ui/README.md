# @nucss/nitro-ui

CSS for [NitroUI](https://github.com/margelo/nitro-ui) apps on iOS and Android: `.css` files and `className`, with
the cascade, selectors including `:has()`, custom properties, `@media` and container queries, block, flex and grid
layout, transitions and animations, `@font-face` and nested `Text`. A native engine runs the CSS. The compiler runs
at build time and ships as WebAssembly: no Rust toolchain.

The packages are `0.x`: APIs and behavior may change between minor versions. Overview, examples and status:
[the repository](https://github.com/sakhnyuk/nucss).

## Install

[Move an app from the separate packages](https://github.com/sakhnyuk/nucss/blob/main/docs/MIGRATING-NITRO-UI.md).

```sh
bun add @nucss/nitro-ui
# npm: npm install @nucss/nitro-ui
```

Merge these entries into `app.json`. Keep your other modules, plugins and settings.

```json
{
  "modules": ["Modules/*", "node_modules/@nucss/nitro-ui"],
  "layoutEngine": "@nucss/nitro-ui/layout",
  "bundler": { "plugins": ["@nucss/nitro-ui/bundler"] }
}
```

Then run `bun run nitro-ui prepare` and build the app. It is built for NitroUI `~0.6.1`; apps run on iOS 16.0 and
Android API 26 and up. The engine ships inside this package. Use `@nucss/nitro-ui/layout` only in
`layoutEngine`. For Tailwind CSS 4, add `@nucss/tailwind` at the same version and replace the CSS
plugin with `@nucss/tailwind/bundler`.

## Use

```tsx
import { Image, ScrollView, Text, TextInput, View } from '@nucss/nitro-ui'
import '@nucss/nitro-ui/base.css' // optional: `box-sizing: border-box` everywhere
import './app.css'

export function Card() {
  return (
    <View className="card">
      <Text className="title">Hello</Text>
    </View>
  )
}
```

## Documentation

- [Getting started](https://github.com/sakhnyuk/nucss/blob/main/docs/GETTING-STARTED.md)
- [From React Native](https://github.com/sakhnyuk/nucss/blob/main/docs/FROM-REACT-NATIVE.md): the defaults are
  CSS's
- [CSS support](https://github.com/sakhnyuk/nucss/blob/main/docs/CSS-SUPPORT.md)
- [All pages](https://github.com/sakhnyuk/nucss/blob/main/docs/README.md)
- Tailwind CSS 4: the package `@nucss/tailwind`

MIT. Licences of the code inside: `THIRD-PARTY-NOTICES.md` and `layout/THIRD-PARTY-NOTICES.md`.

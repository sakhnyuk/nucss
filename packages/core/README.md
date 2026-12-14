# nucss

CSS for [NitroUI](https://github.com/margelo/nitro-ui) apps on iOS and Android: `.css` files and `className`, with
the cascade, selectors including `:has()`, custom properties, `@media` and container queries, block, flex and grid
layout, transitions and animations, `@font-face` and nested `Text`. A native engine runs the CSS. The compiler runs
at build time and ships as WebAssembly: no Rust toolchain.

The packages are `0.x`: APIs and behavior may change between minor versions. Overview, examples and status:
[the repository](https://github.com/sakhnyuk/nucss).

## Install

```sh
bun add @nucss/core @nucss/layout
# npm: npm install @nucss/core @nucss/layout
```

In `app.json`:

```json
{
  "layoutEngine": "@nucss/layout",
  "bundler": { "plugins": ["@nucss/core/bundler"] }
}
```

Then run `bun run nitro-ui prepare` and build the app. It is built for NitroUI `~0.6.1`; apps run on iOS 16.0 and
Android API 26 and up. `@nucss/layout` is the layout engine `app.json` names: NitroUI looks for it among the app's
own packages, so the app installs it beside `@nucss/core`, at the same version.

## Use

```tsx
import { Image, ScrollView, Text, TextInput, View } from '@nucss/core'
import '@nucss/core/base.css' // optional: `box-sizing: border-box` everywhere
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

MIT. Licences of the code inside: `THIRD-PARTY-NOTICES.md`.

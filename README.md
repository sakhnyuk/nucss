# NuCSS

**CSS for React Native and NitroUI on iOS and Android.**

Import a `.css` file and put `className` on your views. NuCSS (Native Universal CSS) compiles the stylesheet
at build time. A native engine matches selectors, applies the cascade and runs transitions and animations.

**React Native** · [Full setup](docs/RN-FULL.md#setup) · [Lite setup](docs/RN-LITE.md#setup) · [Expo showcase](apps/rn-showcase/README.md)<br>
**NitroUI** · [New or existing app](docs/GETTING-STARTED.md) · [Migration](docs/MIGRATING-NITRO-UI.md) · [NitroUI showcase](showcase/README.md)

[Choose a package](#install) · [Try a component](#a-gate-change) · [Tailwind CSS 4](#tailwind-css-4) · [All docs](docs/README.md)

## One boarding pass, two apps

Both apps use CSS Grid for the flight details, radial masks for the notches and three repeating gradients
for the barcode. These screenshots show the same flight on iOS simulators.

| React Native Full · light | NitroUI · dark |
|:---:|:---:|
| <img src="docs/screens/rn-boarding-pass.png" width="250" alt="Light boarding pass from Oslo to Lisbon in the React Native app"> | <img src="docs/screens/showcase-boarding-pass.png" width="250" alt="Dark boarding pass from Oslo to Lisbon in the NitroUI app"> |
| [Component](apps/rn-showcase/src/screens/blocks/boarding-pass/BoardingPass.tsx) · [Stylesheet](apps/rn-showcase/src/screens/blocks/boarding-pass/boarding-pass.css) | [Component](showcase/src/blocks/boarding-pass/BoardingPass.tsx) · [Stylesheet](showcase/src/blocks/boarding-pass/boarding-pass.css) |

<details>
<summary>See the barcode CSS used in both apps</summary>

```css
.bp-barcode {
  flex: 1;
  background-image:
    repeating-linear-gradient(90deg, oklch(0.18 0 0) 0 2px, transparent 2px 9px),
    repeating-linear-gradient(90deg, oklch(0.18 0 0) 0 1px, transparent 1px 5px),
    repeating-linear-gradient(90deg, oklch(0.18 0 0) 0 3px, transparent 3px 13px);
  background-position: 0 0, 2px 0, 5px 0;
}
```

</details>

## A gate change

This example works in React Native Full, React Native Lite and NitroUI. After [setup](#install), start your
`Gate.tsx` file with the import for your app.

| React Native | NitroUI |
|---|---|
| `import { Text, View } from 'react-native'` | `import { Text, View } from '@nucss/nitro-ui'` |

Use the same component body and stylesheet in both apps.

```tsx
import './gate.css'

export function Gate({ previous }: { previous?: string }) {
  return (
    <View className="gate">
      <Text>Gate D7</Text>
      {previous ? <Text className="previous">Was {previous}</Text> : null}
    </View>
  )
}
```

```css
/* gate.css */
.gate {
  --accent: #b5410e;
  display: flex;
  flex-direction: row;
  gap: 8px;
  padding: 12px;
  background-color: white;
  color: #172033;
}

.gate:has(.previous) { color: var(--accent); }
.previous { opacity: 0.75; }

@media (prefers-color-scheme: dark) {
  .gate { --accent: #ffb36b; background-color: #172033; color: white; }
}
```

Render `<Gate />`, then try `<Gate previous="D12" />`. When the previous gate appears, `:has()` matches
the parent and both labels inherit its accent color. Switch the device to dark mode to see the palette
change. With the dev server running, edit `gate.css` to update the screen without losing component state.

## Install

Choose one package per app. Each setup guide covers the bundler and native build. The packages ship
a prebuilt engine and a WebAssembly compiler, so you can build your app without Rust.

| App | Package and setup | Layout and drawing | iOS | Android |
|---|---|---|---|---|
| React Native Full | [`@nucss/rn`](docs/RN-FULL.md#setup) | Grid, block layout, container queries, gradients and masks | 16.0+ | API 24+ |
| React Native Lite | [`@nucss/rn-lite`](docs/RN-LITE.md#setup) | Yoga and stock React Native views | 15.1+ | API 24+ |
| NitroUI | [`@nucss/nitro-ui`](docs/GETTING-STARTED.md#install) | Grid, block layout, container queries, gradients and masks | 16.0+ | API 26+ |

**React Native** · Use Fabric `>=0.86.3 <0.89.0`. Keep importing components from `react-native` and
configure Metro. Both profiles work independently of NitroUI. Expo needs a native development or release
build. See [Expo with Full](docs/RN-FULL.md#expo-development-builds) or [Expo with Lite](docs/RN-LITE.md#expo-development-builds).

**NitroUI** · Use NitroUI `~0.6.1`. Import CSS components from `@nucss/nitro-ui` and select
`@nucss/nitro-ui/layout` in `app.json`. NitroUI's own components keep their `layout` prop.
See [which components to import](docs/COMPONENTS.md).

All three packages support `arm64-v8a` and `x86_64` on Android.

## Tailwind CSS 4

All three packages work with [`@nucss/tailwind`](packages/tailwind/README.md). Match its version to your
NuCSS package. Tailwind generates CSS from your classes, so utilities follow the same layout and drawing
limits as handwritten CSS. For example, `grid-cols-2` needs React Native Full or NitroUI.

```tsx
<View className="flex flex-row gap-2 rounded-xl bg-white p-3 dark:bg-slate-900">
  <Text className="font-semibold text-slate-900 dark:text-white">Gate D7</Text>
  <Text className="text-orange-700 dark:text-orange-300">Was D12</Text>
</View>
```

[React Native setup](packages/tailwind/README.md#react-native-fabric) · [NitroUI setup](packages/tailwind/README.md#nitroui)

## CSS support

Invalid CSS fails the build. The compiler warns when it drops valid CSS that your integration does
not support. The packages are `0.x` and APIs and behavior may change between minor versions.

- [React Native Full](docs/RN-FULL.md#supported-css-targetprofilernfull) · [Lite](docs/RN-LITE.md#supported-and-dropped-css-targetprofilernlite) · [Fabric limitations](docs/RN-FULL.md#current-boundaries)
- [CSS support in NitroUI](docs/CSS-SUPPORT.md) · [iOS and Android differences](docs/PLATFORMS.md)
- [Documentation](docs/README.md) · [Roadmap](ROADMAP.md) · [Report a bug or request CSS support](https://github.com/sakhnyuk/nucss/issues/new/choose)

## Contributing

[Build and test](CONTRIBUTING.md) · [Architecture](docs/internals/ARCHITECTURE.md) · [Benchmarks](docs/internals/BENCH.md) · [App size](docs/internals/SIZE.md)

## Thanks

[React Native](https://github.com/facebook/react-native), [NitroUI](https://github.com/margelo/nitro-ui) by
Margelo, [Taffy](https://github.com/DioxusLabs/taffy), Servo's [rust-cssparser](https://github.com/servo/rust-cssparser)
and [Tailwind CSS](https://github.com/tailwindlabs/tailwindcss). The compiler uses MDN data for CSS names.

The NitroUI team does not make or endorse NuCSS.

## Licence

[MIT](LICENSE).

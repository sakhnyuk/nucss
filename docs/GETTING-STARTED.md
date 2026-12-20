# Getting started with NitroUI

Use `@nucss/nitro-ui` with NitroUI `~0.7.0` on iOS 16.0+ or Android API 26+.
For React Native Fabric, follow the [Full](RN-FULL.md#setup) or [Lite](RN-LITE.md#setup) guide.

## Install

You need [NitroUI's build tools](https://github.com/margelo/nitro-ui/blob/main/packages/create-nitro-ui/README.md).
Install Bun even if you manage packages with npm. For iOS, install Xcode. For Android, install a JDK
and the Android SDK and put `adb` on your `PATH`. The package ships a prebuilt engine and compiler.

### New app

```sh
bunx create-nitro-ui@0.7.0 MyApp --no-install
cd MyApp
```

### Existing app

Start in your app directory. If the app already uses separate NuCSS packages, follow the [migration guide](MIGRATING-NITRO-UI.md).
Update the NitroUI SDK packages together and rebuild the native app. NitroUI 0.7.0 uses a new Hermes compiler.
Run `bun run nitro-ui upgrade --json` to check the native project revisions. Replace `createListDataSource<T>()` with
`new ListDataSource<T>()` from `nitro-ui-renderer` and remove `scaleZ` from NitroUI style props. CSS
`transform: scaleZ(...)` still works.

### Add NuCSS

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

For [Tailwind CSS 4](../packages/tailwind/README.md#nitroui), install `@nucss/tailwind` at the same
version as `@nucss/nitro-ui`. Replace the CSS plugin with `@nucss/tailwind/bundler` and put
`@import "@nucss/tailwind";` first in your stylesheet.

## Write CSS

Create `src/app.css`.

```css
.screen { padding: calc(env(safe-area-inset-top) + 24px) 24px; }
.title { color: #5b5bd6; font-size: 28px; font-weight: 600; }
```

In a new app, replace `src/App.tsx` with the following component. In an existing app,
import the stylesheet and use the same components in a screen.

```tsx
import { Text, View } from '@nucss/nitro-ui'
import './app.css'

export function App() {
  return (
    <View className="screen">
      <Text className="title">Hello, CSS</Text>
    </View>
  )
}
```

## Run the app

```sh
bun run nitro-ui prepare
bun run start
```

With npm, run `npx nitro-ui prepare` and `npm run start`. Press `i` for iOS or `a` for Android.
Look for “Hello, CSS” and change the color in `src/app.css`. The text updates when you save.

After editing `app.json`, run `prepare` again, restart the dev server and rebuild.
See [build errors](TROUBLESHOOTING.md#the-app-does-not-build) and
[choosing a device](TROUBLESHOOTING.md#the-app-opens-on-another-device).

## Stylesheet defaults

- Import `@nucss/nitro-ui/base.css` before `./app.css` for `border-box` sizing on every box.
  Without it, boxes use CSS's `content-box`.
- Type selectors are the component names: `View`, `Text`, `ScrollView`, `Image`, `TextInput`.
- Every `.css` file the app imports is compiled into one stylesheet, in the order the imports run.
- With the dev server running, saving a `.css` file changes the app without a reload; component state and scroll
  positions stay.
- TypeScript: the declaration for `import './app.css'` comes with `@nucss/nitro-ui`. A project that never imports
  `@nucss/nitro-ui` itself adds `/// <reference types="@nucss/nitro-ui/css" />` to one of its files.

Loading, `@import`, images and errors: [how CSS reaches the app](CSS-LOADING.md).

## Next

- [From React Native](FROM-REACT-NATIVE.md): the defaults differ.
- [Layout](LAYOUT.md), [selectors and states](SELECTORS.md), [motion](NITRO-MOTION.md).
- [Values in JS and theming](NITRO-HOOKS.md).
- [Images and fonts](FONTS-AND-IMAGES.md), [nested text](TEXT.md), [scrolling](SCROLL.md).
- [Tailwind CSS](NITRO-TAILWIND.md).
- [CSS support](CSS-SUPPORT.md) and [troubleshooting](TROUBLESHOOTING.md).

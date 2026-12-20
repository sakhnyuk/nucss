# Tailwind CSS for React Native

Use Tailwind CSS 4 with either [Full](RN-FULL.md#setup) or [Lite](RN-LITE.md#setup).
Start with a working Fabric app and match the Tailwind plugin to your NuCSS version.

<!-- rn-imports -->

For Full, replace `@nucss/rn-lite` with `@nucss/rn` in the examples below.

<!-- /rn-imports -->

## Install

```sh
npm install --save-exact @nucss/tailwind@0.5.0 tailwindcss@4
```

## Configure Metro

Keep the Metro wrapper from your profile. Here is a bare app configuration.

```js
// metro.config.js
const { getDefaultConfig } = require('@react-native/metro-config')
const { withNucss } = require('@nucss/rn-lite/metro')

module.exports = withNucss(getDefaultConfig(__dirname))
```

In Expo, keep `expo/metro-config` for
`getDefaultConfig` and pass `{ "tailwind": true }` to your profile's config plugin
in `expo.plugins` to check the installation. Use a development build.

## Import your stylesheet

```css
/* global.css */
@import "@nucss/tailwind";
```

```tsx
import './global.css'
import { Text, View } from 'react-native'
```

Import the stylesheet once before rendering the app. Restart Metro.
For an app that also uses React Native Web, replace the CSS import with
`@import "@nucss/tailwind/react-native-web.css";` so utilities can override web resets.

<!-- include -->
[Platform variants](TAILWIND.md#platform-variants)

Metro discards rules that cannot match the build target. On native, the engine
checks the remaining conditions, including dark mode. Metro resolves `web:`
before the browser sees the CSS.

## Screen size and control states

Use `md:` for window width. In Lite, reveal a hidden row with `hidden md:flex`.
Full also supports `@md:` to respond to a container.
Both profiles support `checked:` and `invalid:` on native. See
[interactive states](RN-STYLING.md#interactive-states).

## Hairline borders

Use `border-b-hairline border-separator` for a divider. The width is `1px`
below 2× density, `0.5px` from 2× to below 3×, and `calc(1px / 3)` from 3× up.

<!-- include -->
[Safe-area utilities](TAILWIND.md#safe-area-utilities)

<!-- include -->
[Platform colors in the theme](TAILWIND.md#platform-colors-in-the-theme)

## Warnings and errors

If a class is missing, write the full class name in the source. The scanner
cannot assemble `'bg-' + color`. Metro warns and skips a malformed arbitrary
value such as `w-[12ppx]` in a scanned class. Invalid CSS in your stylesheet,
including an invalid `@apply`, stops the build.

## Limits

Lite warns and drops Grid, container queries, gradients and masks.
Use Flexbox, window breakpoints and solid backgrounds, or
[switch to Full](RN-SETUP-OPTIONS.md#switching-from-lite-to-full). Check
[shared Fabric limits](RN-STYLING.md#shared-fabric-limits) and
[iOS and Android differences](PLATFORMS.md) for platform caveats.

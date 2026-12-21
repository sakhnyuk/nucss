# `@nucss/rn` Expo Showcase (`apps/rn-showcase`)

Flagship Expo Development Build showcasing [`@nucss/rn`](../../docs/RN-FULL.md) (`TargetProfile::RnFull`: Rust Taffy Grid/Block/`@container`, native `CssPaint`, native `CssMotion`, cascade, and [`@nucss/tailwind`](../../packages/tailwind/README.md)) on stock React Native Fabric (`0.88.2`) with Expo SDK 58 and Expo Router native tabs (`expo-router/native-tabs`).

## What Is Inside

- **Screens:** seven complete screens drawn in CSS (FM radio, Boarding pass, Weather, Chat list and thread, Wallet, Day planner, Training summary) using radial mask cutouts, repeating-gradient barcodes and skies, `:has()`, `@container`, conic arcs, and `@starting-style`.
- **Tailwind:** interactive Tailwind CSS 4 playground demonstrating `@container`, CSS Grid (`grid-cols-*`, `col-span-*`, `auto-fill`), gradients, inset and layered shadows, `dark:` / `ios:` / `android:` variants, `:active` / `:focus-within` / `:has()`, `oklch()`, `color-mix()`, and runtime CSS custom properties.
- **Docs:** nine live interactive pages focused on CSS capabilities unavailable in stock React Native (CSS Grid, Block & Sizing, `@container` & `cq*`, Paint & Gradients, Masks/Clip/Blend, Transforms & 3D, Motion, Selectors & Cascade, Colors & Theming with all 26 platform color roles and `useCSSVariable`).
- **Global Theme:** `System` / `Light` / `Dark` switcher synchronizing `@nucss/rn` (`setColorScheme` + `documentElement`) with native `Appearance` chrome (native Tab Bar, navigation headers, status bar).

## FM radio

Open **Screens → FM radio** or use `nucss-showcase://screens/radio`. Tap a frequency to change
the station. [React](src/screens/blocks/radio/Radio.tsx) updates the name and the selected class.
[CSS](src/screens/blocks/radio/radio.css) uses `:has()` to set the case and label color, draws the
record with gradients and spins the label unless Reduce Motion is on. Tailwind supplies the three-column
grid. The demo has no audio. [Try the same CSS in your browser](https://nucss.dev/showcase/#radio).

DM Serif Display ships under the [SIL Open Font License](src/screens/blocks/radio/OFL.txt).

## Running Locally

1. From the repository root, [build the shared artifacts and the Full library](../../CONTRIBUTING.md#react-native-fabric)
   for the platform you want to run. Include `x86_64` for an Intel Android emulator.
2. Install dependencies (`--install-links` copies workspace `@nucss/*` packages like published tarballs, and `--legacy-peer-deps` bypasses npm strict peer resolution between React 19.3 and transitive peer ranges):

```sh
cd apps/rn-showcase
npm install --install-links --legacy-peer-deps
```

3. Generate native projects via Continuous Native Generation (`ios/` and `android/` are gitignored) and launch on port `8087`:

```sh
npx expo prebuild --platform ios
npm run ios
# or
npx expo prebuild --platform android
npm run android
```

After rebuilding local packages, refresh the copies in `node_modules` before rebuilding the app.

To start Metro separately on port `8087`:

```sh
npm run start
```

Typecheck:

```sh
npm run typecheck
```

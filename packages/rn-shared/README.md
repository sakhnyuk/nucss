# `@nucss/rn-shared`

Shared pure-JS runtime, Metro bundler integration, WebAssembly CSS compiler (`metro/nuc_css.wasm`), Web pass-through, Jest mocks, and Expo Config Plugin core used by `@nucss/rn-lite` and `@nucss/rn`.

Install one public package, [Full](https://github.com/sakhnyuk/nucss/blob/main/docs/RN-FULL.md)
or [Lite](https://github.com/sakhnyuk/nucss/blob/main/docs/RN-LITE.md), in a Fabric app on React Native
`>=0.86.3 <0.89.0`. Each depends on this package at its exact version. Use the profile's Metro and
Expo entry points and let npm resolve Shared. React Native is an optional peer here for build tools.

## Contents

- `src/` and `types/`: React Native Fabric runtime hooks, prop normalization, stylesheet registration, reactive environment bindings, `documentElement`, `CSSScope`, `useCSSVariable`, `useColorScheme`, `resetMotion`, and `registerCssTarget`.
- `web/`: Pure-ESM pass-through runtime for `react-native-web`, Expo Web, Vite, and SSR.
- `metro/`: Build-time CSS compiler (`nuc_css.wasm`), DFS serializer, transformer, Tailwind worker, and `createWithNucss`.
- `jest/`: Shared Jest mock factory and module mapper helpers.
- `plugin/`: Shared Expo Config Plugin factory (`createNucssExpoPlugin`).

Contains no native iOS or Android code and participates in no React Native autolinking.

## License

MIT — see [LICENSE](https://github.com/sakhnyuk/nucss/blob/main/packages/rn-shared/LICENSE) and [THIRD-PARTY-NOTICES.md](https://github.com/sakhnyuk/nucss/blob/main/packages/rn-shared/THIRD-PARTY-NOTICES.md).

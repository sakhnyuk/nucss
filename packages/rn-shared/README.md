# `@nucss/rn-shared`

Shared pure-JS runtime, Metro bundler integration, WebAssembly CSS compiler (`metro/nuc_css.wasm`), Web pass-through, Jest mocks, and Expo Config Plugin core used by `@nucss/rn-lite` and `@nucss/rn`.

## Contents

- `src/` and `types/`: React Native Fabric runtime hooks, prop normalization, stylesheet registration, reactive environment bindings, `documentElement`, `CSSScope`, `useCSSVariable`, `useColorScheme`, `resetMotion`, and `registerCssTarget`.
- `web/`: Pure-ESM pass-through runtime for `react-native-web`, Expo Web, Vite, and SSR.
- `metro/`: Build-time CSS compiler (`nuc_css.wasm`), DFS serializer, transformer, Tailwind worker, and `createWithNucss`.
- `jest/`: Shared Jest mock factory and module mapper helpers.
- `plugin/`: Shared Expo Config Plugin factory (`createNucssExpoPlugin`).

Contains no native iOS or Android code and participates in no React Native autolinking.

## License

MIT — see [LICENSE](https://github.com/sakhnyuk/nucss/blob/main/packages/rn-shared/LICENSE) and [THIRD-PARTY-NOTICES.md](https://github.com/sakhnyuk/nucss/blob/main/packages/rn-shared/THIRD-PARTY-NOTICES.md).

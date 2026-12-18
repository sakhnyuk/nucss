# @nucss/nitro-ui/layout

The layout provider of [nucss](https://github.com/sakhnyuk/nucss), CSS for
[NitroUI](https://github.com/margelo/nitro-ui) apps: the engine that runs the cascade and lays views out, prebuilt
for iOS (device and simulator) and Android (`arm64-v8a`, `x86_64`). It implements NitroUI's
[layout provider contract](https://github.com/margelo/nitro-ui/blob/main/packages/nitro-ui-layout/README.md). Views
without CSS follow NitroUI's `layout` prop.

The provider ships inside [`@nucss/nitro-ui`](../). Select it in the app's `app.json`:

```json
{ "layoutEngine": "@nucss/nitro-ui/layout" }
```

Run `bun run nitro-ui prepare` and rebuild the native app. The CLI resolves the provider through
`@nucss/nitro-ui/layout/package.json`. The provider has its own Swift and CMake targets.

Minimum versions: iOS 16.0, Android API 26.

[Documentation](https://github.com/sakhnyuk/nucss/blob/main/docs/README.md). MIT. Licences of the code inside:
`THIRD-PARTY-NOTICES.md`.

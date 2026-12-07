# @nucss/layout

The layout provider of [nucss](https://github.com/sakhnyuk/nucss), CSS for
[NitroUI](https://github.com/margelo/nitro-ui) apps: the engine that runs the cascade and lays views out, prebuilt
for iOS (device and simulator) and Android (`arm64-v8a`, `x86_64`). It implements NitroUI's
[layout provider contract](https://github.com/margelo/nitro-ui/blob/main/packages/nitro-ui-layout/README.md). Views
without CSS follow NitroUI's `layout` prop.

You do not import it. `@nucss/core` depends on it at the same version, and the app selects it in `app.json`:

```json
{ "layoutEngine": "@nucss/layout" }
```

NitroUI looks the layout engine up among the app's own packages, so the app installs it beside `@nucss/core`, at
the same version:

```sh
bun add @nucss/core @nucss/layout
```

`@nucss/core`'s bundler plugin stops the build with the reason when `layoutEngine` names another engine, or this one
at another version.

Minimum versions: iOS 16.0, Android API 26.

[Documentation](https://github.com/sakhnyuk/nucss/blob/main/docs/README.md). MIT. Licences of the code inside:
`THIRD-PARTY-NOTICES.md`.

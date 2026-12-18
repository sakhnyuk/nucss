# Move a NitroUI app to one NuCSS package

Use this guide if your app uses `@nucss/core` or `@nucss/layout`. The components, compiler and native engine
ship together in `@nucss/nitro-ui`. React Native [Full](RN-FULL.md) and [Lite](RN-LITE.md) keep their imports
and Metro configuration.

## 1. Remove the old dependencies

Stop the dev server. Work in the app directory and use the same package manager throughout. A NitroUI app
can run `nitro-ui prepare` in `postinstall`. Skip scripts for this removal so preparation cannot try to load
a provider you just removed. Remove only the packages listed directly in your app's `package.json`.
If `@nucss/layout` came through `@nucss/core`, leave it out of the removal command.

For plain CSS, run one of these commands.

```sh
bun remove --ignore-scripts @nucss/core @nucss/layout
# or
npm uninstall --ignore-scripts @nucss/core @nucss/layout
```

**If you use Tailwind**, use this removal command instead. Keep your existing Tailwind CSS 4 dependency.
The bundler plugin imports the NuCSS compiler, so update `@nucss/tailwind` together with the NitroUI package.

```sh
bun remove --ignore-scripts @nucss/core @nucss/layout @nucss/tailwind
# or
npm uninstall --ignore-scripts @nucss/core @nucss/layout @nucss/tailwind
```

## 2. Update imports and app.json before installing

Replace these paths in TypeScript, JavaScript, CSS, type references and build configuration. Component names
and CSS declarations stay the same.

| Where | Old | New |
|---|---|---|
| Component imports and re-exports | `@nucss/core` | `@nucss/nitro-ui` |
| TypeScript `types` or triple-slash reference | `@nucss/core/css` | `@nucss/nitro-ui/css` |
| JS import or CSS `@import` | `@nucss/core/base.css` | `@nucss/nitro-ui/base.css` |
| CSS plugin or plugin wrapper | `@nucss/core/bundler` | `@nucss/nitro-ui/bundler` |
| Package metadata | `@nucss/core/package.json` | `@nucss/nitro-ui/package.json` |
| Provider metadata in build tools | `@nucss/layout/package.json` | `@nucss/nitro-ui/layout/package.json` |
| `layoutEngine` in `app.json` | `@nucss/layout` | `@nucss/nitro-ui/layout` |
| `modules` entry in `app.json` | `node_modules/@nucss/core` | `node_modules/@nucss/nitro-ui` |

Merge these entries into your existing `app.json`. Keep the app name, other settings, module patterns and
plugin order. Include the NuCSS module once. The CLI resolves the provider inside that module using
`@nucss/nitro-ui/layout/package.json`. Never install the `/layout` subpath separately.

```json
{
  "layoutEngine": "@nucss/nitro-ui/layout",
  "modules": ["Modules/*", "node_modules/@nucss/nitro-ui"],
  "bundler": { "plugins": ["@nucss/nitro-ui/bundler"] }
}
```

For Tailwind keep `@nucss/tailwind/bundler` as the only CSS plugin and keep `@import "@nucss/tailwind";`
in your stylesheet. The plugin already runs the NuCSS compiler.

## 3. Install, prepare and rebuild

For plain CSS, install the one package.

```sh
bun add @nucss/nitro-ui
# or
npm install @nucss/nitro-ui
```

For Tailwind, install both at the same version instead. Pin the pair and update them together to keep
the bundler plugin's exact peer dependency satisfied.

```sh
bun add --exact @nucss/nitro-ui @nucss/tailwind
# or
npm install --save-exact @nucss/nitro-ui @nucss/tailwind
```

Review the manifest and lockfile for leftover direct dependencies on either old package. Run preparation
again and start the dev server.

```sh
bun run nitro-ui prepare
bun run start
```

With npm, run `npx nitro-ui prepare` and `npm run start`. Press `i` to rebuild for the iOS simulator or `a`
for a connected Android device. Rebuild each native target you use so it links the bundled provider.
Check a styled view and a Grid layout. If preparation or bundling stops, see
[build errors](TROUBLESHOOTING.md#the-app-does-not-build).

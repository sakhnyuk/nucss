# Tailwind CSS 4 and native utilities

Choose your app for installation, platform variants and troubleshooting.

- [React Native Full and Lite](RN-TAILWIND.md)
- [NitroUI](NITRO-TAILWIND.md)

## Platform variants

Give a gate row different top padding on iOS and Android. Apply a dark background only on
Android in dark mode.

```tsx {2}
<View
  className="gate ios:pt-4 android:pt-2 android:dark:bg-black"
>
  <Text className="text-label">
    Gate D7
  </Text>
</View>
```

With the default spacing scale, the label gets twice as much space above it
on iOS as on Android.

- `ios:` applies on iOS through `@media (platform: ios)`.
- `android:` applies on Android through `@media (platform: android)`.
- `native:` applies on either platform.

With plain Tailwind imports, add `@import "@nucss/tailwind/variants.css";`
to enable platform variants. The default NuCSS entry already includes them.
`dark:` follows the active scheme, including overrides from `setColorScheme`.

If the padding stays the same, check for an unlayered `.gate { padding: 12px; }` rule.
It overrides the default entry's layered utilities. Move the base padding into
`@layer components` so the utilities can win. See [the cascade](CASCADE.md#class-order-and-layers).

## Platform colors in the theme

`@nucss/tailwind` adds the platform's color and text roles to the theme: `text-label`, `bg-background`,
`border-separator`, `bg-accent text-on-accent`, `bg-system-red/50`, `text-body`, `text-headline`
([color roles](JS-VALUES.md#color-roles)). An app that declares a role's name, as shadcn/ui does with `--background`
and `--accent` on `:root`, replaces the role where its declaration reaches.

## Safe-area utilities

`@nucss/tailwind` includes `safe-area.css`, which defines Tailwind 4
`@utility` rules over `env(safe-area-inset-*, 0px)`:

- Static utilities: `p/m/inset-*-safe` (all physical sides, `x`/`y` axes, and RTL-aware logical sides `ps`/`pe`/`ms`/`me`/`start`/`end` via `&:where(:dir(rtl))`).
- Functional offset utilities: `*-safe-offset-*` (`calc(env(safe-area-inset-*, 0px) + ...)`) accepting spacing scale numbers, `--spacing-*` theme tokens, and CSS `<length>` arbitrary values (for CSS variables, include Tailwind's length type hint such as `pt-safe-offset-[length:var(--gap)]`).
- Functional minimum utilities: `*-safe-or-*` (`max(env(safe-area-inset-*, 0px), ...)`), accepting the same spacing scale, theme tokens, and `<length>` arbitrary values.

## More guides

- <a id="screen-size-and-control-states"></a>[Breakpoints and states in React Native](RN-TAILWIND.md#screen-size-and-control-states)
- <a id="hairline-borders"></a>[Hairlines in React Native](RN-TAILWIND.md#hairline-borders)
- <a id="warnings-and-errors"></a>[Metro warnings and errors](RN-TAILWIND.md#warnings-and-errors)

- <a id="how-it-works"></a>[How the NitroUI plugin works](NITRO-TAILWIND.md#how-it-works)
- <a id="parity-with-chrome"></a>[Parity with Chrome](NITRO-TAILWIND.md#parity-with-chrome)
- <a id="what-real-code-uses"></a>[What real code uses](NITRO-TAILWIND.md#what-real-code-uses)
- <a id="limits"></a>[NitroUI limits](NITRO-TAILWIND.md#limits)
- <a id="speed-of-an-edit"></a>[Speed of an edit](NITRO-TAILWIND.md#speed-of-an-edit)

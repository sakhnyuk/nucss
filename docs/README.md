# NuCSS documentation

## Start here

| App | Install and configure | Run an example | Upgrade |
|---|---|---|---|
| React Native (Fabric) | [Full](RN-FULL.md#setup) · [Lite](RN-LITE.md#setup) · [Options](RN-SETUP-OPTIONS.md) | [Expo showcase](../apps/rn-showcase/README.md) | [Update Lite or switch to Full](RN-SETUP-OPTIONS.md#updating-and-switching-profiles) |
| NitroUI | [New or existing app](GETTING-STARTED.md) | [NitroUI showcase](../showcase/README.md) | [Migrate from separate packages](MIGRATING-NITRO-UI.md) |

[Compare packages](../README.md#install) · [Tailwind CSS 4](TAILWIND.md) · [Roadmap](../ROADMAP.md)

## Writing CSS

[What CSS brings to native apps](CSS-FOR-NATIVE-APPS.md) · [How NuCSS works](HOW-IT-WORKS.md) · [The CSS cascade](CASCADE.md) ·
[Hooks and packages](JS-VALUES.md#hooks-and-packages) · [Tailwind platform variants](TAILWIND.md#platform-variants)

| Topic | React Native | NitroUI |
|---|---|---|
| Overview | [React Native](RN-OVERVIEW.md) | [NitroUI](NITRO-OVERVIEW.md) |
| How it works | [Fabric integration](RN-HOW-IT-WORKS.md) | [Layout provider](NITRO-HOW-IT-WORKS.md) |
| CSS support | [Full](RN-FULL.md#supported-css-targetprofilernfull) · [Lite](RN-LITE.md#supported-and-dropped-css-targetprofilernlite) · [Limits](RN-STYLING.md#shared-fabric-limits) | [Compiler reference](CSS-SUPPORT.md) · [iOS and Android](PLATFORMS.md) |
| Components | [Styling components](RN-STYLING.md) · [Targets & composite props](RN-TARGETS.md) | [Components and props](COMPONENTS.md) · [Third-party views](THIRD-PARTY-VIEWS.md) |
| Layout | [Full layout](RN-FULL.md#layout-taffy-via-css-layout) · [Yoga in Lite](RN-LITE.md#supported) | [CSS defaults](FROM-REACT-NATIVE.md) · [Layout](LAYOUT.md) |
| Selectors | [Inheritance and states](RN-STYLING.md#inheritance-and-selectors) | [Attributes and states](SELECTORS.md) |
| Themes | [Hooks and theming](RN-HOOKS.md) | [Hooks and theming](NITRO-HOOKS.md) |
| Fonts | [Local fonts](RN-STYLING.md#fonts-and-images) | [Images and fonts](FONTS-AND-IMAGES.md) |
| Motion | [Fabric support](RN-MOTION.md) | [Transitions and animations](NITRO-MOTION.md) |
| Tailwind CSS 4 | [Metro](RN-TAILWIND.md) | [Bundler plugin](NITRO-TAILWIND.md) · [Parity with Chrome](TAILWIND-PARITY.md) |
| Web & Jest | [Web, Expo Web and Jest](RN-WEB-AND-TESTS.md) | — |
| Troubleshooting | [Full](RN-FULL.md#troubleshooting) · [Lite](RN-LITE.md#troubleshooting) | [Warnings and troubleshooting](TROUBLESHOOTING.md) |

Both Fabric profiles share the styling, target, setup-options, web/Jest, theming and motion guides above.

For NitroUI, also see [CSS loading and hot reload](CSS-LOADING.md), [stacking and presses](STACKING.md),
[scrolling](SCROLL.md) and [nested text](TEXT.md).

## Working on NuCSS

- [Build the documentation site](../site/README.md)
- [Contributing](../CONTRIBUTING.md): rules, building and testing
- [Architecture](internals/ARCHITECTURE.md) · [React Native Fabric internals](internals/RN-ARCHITECTURE.md)
- [NitroUI](internals/NITRO-UI.md): what nucss uses from it, and the gaps
- [Motion](internals/MOTION.md) · [Android](internals/ANDROID.md)
- [Benchmarks](internals/BENCH.md) · [App size](internals/SIZE.md) · [Layout performance](internals/TAFFY-PERF.md) ·
  [Android performance](internals/ANDROID-PERF.md)
- [Releasing](internals/RELEASE.md)

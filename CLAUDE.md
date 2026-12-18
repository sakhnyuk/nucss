# nucss — notes for agents

nucss compiles CSS at build time for React Native Fabric and NitroUI on iOS and Android.
[Full](docs/RN-FULL.md) and [Lite](docs/RN-LITE.md) share Metro and a Fabric commit hook. Lite uses Yoga and
stock views. Full adds Taffy layout and native painting. NitroUI uses nucss as its layout provider.

Edit shared painters in `native/paint/` and Fabric C++ in `native/rn-cpp/`. Run `bun scripts/sync-native-shared.ts`
to refresh the generated package copies. See [shared native sources](CONTRIBUTING.md#shared-native-sources).

Read first: [CONTRIBUTING.md](CONTRIBUTING.md) (build and test), [architecture](docs/internals/ARCHITECTURE.md),
[NitroUI](docs/internals/NITRO-UI.md) (what nucss uses from it, and the pinned commit).

## Rules

- **Files in this repository are in English.**
- **CSS first, then React Native, then the platform.** Chrome is the reference for anything CSS defines.
- **Valid CSS that is not supported is a warning** and is dropped, as a browser drops what it lacks. Text that is not
  CSS is an error. Nothing is accepted silently and then ignored.
- **Nothing is styled by default:** only what the author's CSS declares.
- **No change is fitted to a benchmark,** and speed or size are never bought by dropping CSS or React Native
  behavior.
- **State what was measured or run and what was only read.** Record the NitroUI commit a result was obtained on.
- **NitroUI is touched in four places:** the layout provider contract, `registerView`, a view's native object and
  layout node, and the bundler's plugin hook. Anything beyond them is listed in
  [NitroUI](docs/internals/NITRO-UI.md). NitroUI changes often: check the pin.
- **Docs state the present:** no dates, no history, no "it was decided".
- **Run `scripts/test-styles.sh` after changes to the engine, compiler or style handling.** This checks layout
  against Chrome without a device. For native rendering, also run the [device checks](CONTRIBUTING.md#check-styles-on-a-device).
- **Work on a branch and open a pull request.** Never push to `main`.

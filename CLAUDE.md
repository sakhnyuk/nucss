# nucss — notes for agents

nucss runs CSS in [NitroUI](https://github.com/margelo/nitro-ui) apps: a CSS compiler that runs at build time, a
native engine that is NitroUI's layout provider, and a painter each for iOS and Android.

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
- **Work on a branch and open a pull request.** Never push to `main`.

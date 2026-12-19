# NuCSS documentation site

Run these commands in this directory with Node.js 24 and npm.

```sh
npm ci
npm run dev
```

Development mode searches the CSS reference, package diagnostics and navigation. For full-text search
across guides, build the static site and its Pagefind index.

```sh
npm run check
npm run build
npm test
npm run preview
```

The browser tests use installed Google Chrome or the executable named by `CHROME`. They intercept
requests locally and read from `dist/`. The output expects a host rooted at `/`.

## Content

- Edit the [Markdown guides](../docs/README.md) in place. The site renders the top-level guides, keeps
  their heading anchors and links to repository files outside this set. Add new guides to the
  [guide index](src/pages/guides/index.astro).
- [Reference topics](src/catalog.ts) link CSS names and search aliases to a [page template](src/pages/reference/[slug].astro).
  Add specific declarations to `EXAMPLES` in the [compiler probes](../crates/css-compiler/src/support.rs).
  From the repository root run `NUC_BLESS=1 cargo test -p css-compiler --all-features support`.
  Commit [the compiler report](../docs/CSS-SUPPORT.md) and [the JSON results](src/support.json) together.
  The Rust test checks both without `NUC_BLESS`.
- A probe describes one stylesheet. Document painting and platform caveats separately. The boarding pass
  images are iOS screenshots from the two apps. The overlays and gate interaction run in the browser.
  The site checks shared CSS against both showcase files and imports the gate from the root README.
- Use `?package=full`, `?package=lite` or `?package=nitro` to link to a specific selection.

## Releases

Build from the same revision as the packages. The header and install commands use package manifests.
CI checks the site on documentation changes as well as code changes. The build does not publish it.

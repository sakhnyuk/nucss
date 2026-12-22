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
  their heading anchors and links to repository files outside this set. Register each page in the
  [navigation catalog](src/navigation.ts). Its groups supply the index, tree, breadcrumbs,
  previous and next links, and search. Use a shared topic for CSS concepts. Put setup and
  troubleshooting in the appropriate framework group. A topic can link to a heading in a
  longer guide and specify a different destination for Lite.
- To reuse a Markdown section on both framework pages, put `<!-- include -->` on a line
  immediately before a link to the source H2, as in [Tailwind for React Native](../docs/RN-TAILWIND.md).
  The link works in the repository and expands at build time. In a guide that uses the same
  imports in both Fabric profiles, wrap the repository-only substitution note in
  `<!-- rn-imports -->` and `<!-- /rn-imports -->`. The site updates the Lite package name
  in code examples to match the selected profile.
- [Shiki](src/highlight.ts) highlights code at build time. Use `css`, `tsx`, `ts`, `js`, `json`
  or `sh` on a Markdown fence. Add a one-based line or range to emphasize a rule, for example
  `css {6-8}` or `tsx {2}`. Astro's [Code component](src/components/Code.astro) uses the
  filename and accepts `focus={[6, 8]}`. Keep diagrams in unlabelled fences.
- Keep old fragments when moving content. An empty named anchor followed by a link to the
  new section preserves a direct link and gives readers without JavaScript a destination.
  The legacy Tailwind page also routes shared fragments by package.
- [Reference topics](src/catalog.ts) link CSS names and search aliases to a [page template](src/pages/reference/[slug].astro).
  Add specific declarations to `EXAMPLES` in the [compiler probes](../crates/css-compiler/src/support.rs).
  From the repository root run `NUC_BLESS=1 cargo test -p css-compiler --all-features support`.
  Commit [the compiler report](../docs/CSS-SUPPORT.md) and [the JSON results](src/support.json) together.
  The Rust test checks both without `NUC_BLESS`.
- A probe describes one stylesheet. Document painting and platform caveats separately. The boarding pass
  images are iOS screenshots from the two apps. The overlays and gate interaction run in the browser.
  The site checks shared CSS against both showcase files and imports the gate from the root README.
- The [Showcase](src/pages/showcase/index.astro) at `/showcase/` and `/showcase/<slug>/` renders
  seven interactive React Native screens (`FM radio`, `Boarding pass`, `Weather`, `Chat`, `Wallet`,
  `Day planner`, and `Training`) live in the browser from the shared stylesheets in
  [apps/rn-showcase/src/screens/blocks/](../apps/rn-showcase/src/screens/blocks/). Each non-radio
  screen mounts its unmodified stylesheet inside an open Declarative Shadow DOM with a local
  Light/Dark toggle, an interactive CSS rule inspector, and a [screenshot gallery](src/components/ShowcaseGallery.astro)
  of iOS Simulator and Android (`apksim`) Release captures from [docs/screens/](../docs/screens/).
  The [FM radio](src/components/Radio.astro) at `/showcase/#radio` compiles its three Tailwind
  utilities at build time and pairs with [RadioGallery.astro](src/components/RadioGallery.astro).
- Link directly to each framework's overview and architecture guide. The guide URL determines
  the integration. Shared guides show the same examples to everyone. Use `?package=full` or
  `?package=lite` for profile-specific React Native examples. Setup and CSS Reference also
  accept `?package=nitro` for package comparisons.

## Releases

Build from the same revision as the packages. The header and install commands use package manifests.
CI checks the site on documentation changes as well as code changes and runs a Wrangler dry run.
For a push to `main`, CI saves the tested `dist/` as the `documentation-site` artifact for seven days.
After the entire CI run succeeds, [Publish documentation](../.github/workflows/site.yml) deploys that
artifact if the commit is still at the tip of `main`. Pull requests and manual CI runs never publish.

Set the repository Actions secrets `CLOUDFLARE_ACCOUNT_ID` and `CLOUDFLARE_API_TOKEN` for the account
that owns the `nucss` Worker. Use a dedicated token with Workers Scripts edit access for that account.
If either secret is missing, the workflow skips publishing and writes a warning in the job summary.
After adding the secrets or fixing a failed deployment, rerun Publish documentation while the
artifact is available and the commit is still current.

## Publish manually to Cloudflare

The `nucss` Worker serves the static files in `dist/` at [nucss.dev](https://nucss.dev/).
Wrangler manages the custom domain and keeps the workers.dev address available. Astro uses
`https://nucss.dev` for absolute URLs unless you set `SITE_URL` before building.

In a full checkout of the tested revision, run `npm ci` in this directory. Sign in once with
Wrangler, then check the active account before deploying.

```sh
npm exec -- wrangler login --device --use-keyring --scopes account:read user:read workers_scripts:write
npm exec -- wrangler whoami
npm run deploy
```

`npm run deploy` rebuilds the site and search index before uploading them. Wrangler prints the
public URL. Check `/reference/display-grid/?package=lite`, search for a phrase from a guide and
confirm that an unknown path returns HTTP 404. To test routing locally, run `npm run build` and
`npm exec -- wrangler dev --local`.

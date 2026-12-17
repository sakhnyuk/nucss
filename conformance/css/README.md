# CSS conformance: nucss against Chrome

Three checks that compare nucss's engine (`crates/nucss-engine`) with headless Google Chrome on the host, without a
device:

| Check | Command | What it compares |
|---|---|---|
| Frames | `bun compare.ts` | every element's frame in small CSS scenarios |
| Tailwind parity | `bun tailwind.ts` | frames and paint values for every Tailwind class and variant |
| Paint checks | `bun paint-chrome.ts` | what the other two cannot ask: motion timing under a forced state, values in flight at a set time |

The CI scripts use the pinned Chrome for Testing. Direct Bun commands read `CHROME` and fall back to
`/Applications/Google Chrome.app`. Each check writes its results to `build/`.

## Frames

Run these commands in Bash from the repository root.

```bash
# On Linux or macOS
scripts/ci/setup.sh nitro chrome          # once
scripts/ci/chrome-layout.sh               # the PR check, including the provider build

# To inspect individual scenarios with the same browser
source scripts/ci/common.sh
source scripts/ci/chrome-path.sh
cd conformance/css
bun compare.ts                            # differing scenarios and a summary; writes build/report.json
bun compare.ts --all --details            # every scenario; every differing node with both frames
bun compare.ts --filter grid/ --tolerance 0.01 --jobs 4
```

CI passes `--check` to fail if no scenarios match, a scenario differs, compilation fails or a check ends in
an error. Without it, the command reports differences for inspection.

`build/report.json` holds the summary, every row and every frame of both sides, with Chrome's version, the NitroUI
and repository commits, whether the engine's sources had uncommitted changes, and when the dylib was built.

### What is compared

For each node: `[x, y, width, height]` of its border box, with x and y relative to the parent's border box. 1 CSS px
is 1 pt. The tolerance is 0.05 pt by default, because Chrome lays out in 1/64 px.

A scenario (`scenarios/*.ts`, model in `types.ts`) is a CSS string, an element tree and a viewport, 500 × 300 by
default. Each element is a class list; `text(cls, n)` is a text leaf of n words. A scenario is `identical`,
`differs` (the first differing node is printed with both frames), `unsupported` (`nuc-css` refused the stylesheet;
its message is printed) or `error`.

### The two sides

**Chrome** (`chrome.ts`): a single headless Chrome process driven over CDP (`cdp.ts`), with a pool of worker pages
that load each scenario's HTML and evaluate its element frames and hit-test points via `Runtime.evaluate`.

- Every element is a `<div class="…">`. The root sits in an absolutely positioned flex wrapper at the page origin,
  so it establishes a block formatting context, as the engine's layout root does.
- The root's size comes from `@layer nuc-harness { #nuc-root { width: W; height: H } }`, declared before the
  scenario's CSS. The first layer loses to every scenario rule, so the root fills the viewport unless the scenario
  sizes it, as `NLSolve(root, W, H)` does.
- The window is sized so that the page's viewport equals the scenario's. Each page reports its viewport, and a
  mismatch is an error.
- An element with no box (`display: none`, or inside one) reports `[0, 0, 0, 0]`, as the engine does.

**Engine** (`engine.ts`): the scenario's CSS is compiled with `target/debug/nuc-css` and loaded with
`nuc_set_stylesheet`. Every node is created with `NLCreate(0)`: scale 0 means no pixel snapping, so frames are
unrounded. After `NLSolve(root, W, H)` and `NLApplyLayout`, the frames are read with `NLGetFrame`.

**Text leaves** are n words of 30 × 20 pt with no spaces, wrapping between words.

- Chrome: the element holds n inline blocks of 30 × 20 px and has `font-size: 0; line-height: 0`.
- Engine (`measure.ts`): the max-content size is n × 30 on one line. At an available width w the box is
  `clamp(30, w, n × 30)` wide, as CSS fit-content is, and its height is the number of lines × 20. That is what Chrome
  does for a block of inline blocks. It is not `../lib/text.ts`, which mirrors `UILabel`.

### Limits

- **A node without a class** is one of nucss's components without a `className`, which is a CSS box too. Its
  `layout` prop reaches the engine through NitroUI's own `applyLayoutProps`, and Chrome as an inline style
  (`inlineStyle` in `types.ts`). The `defaults/*` scenarios check the CSS defaults this gives; `defaults/x3-*` are
  the 41 React Native idioms of the [provider harness](../README.md) as nucss's components. NitroUI's own
  components are compared in that harness, against Yoga and Starlight.
- **Min-content of a text.** NitroUI's measure contract has no min-content request, so the harness gives the engine
  a text leaf's min-content width, one word, through `nuc_node_set_min_content`, as a text view does in the app.
- **Text leaves** must not use `em` for their own sizes (their font size is 0 in Chrome), and must not be matched by
  `:empty` or by selectors that count children (Chrome's leaf has children, the engine's has none). They should not
  take part in baseline alignment: Chrome's leaf has its baseline at the top of its first line, and the engine's
  leaf gets one synthesized from its bottom edge. Real text would differ from both.
- **The root** must not get margins or a percentage size from the scenario: in Chrome it is a flex item of a
  shrink-to-fit wrapper. An absolute box with no positioned ancestor is not meaningful, because Chrome's containing
  block would be the wrapper.
- One browser engine, Blink. Viewports are set directly via CDP `Emulation.setDeviceMetricsOverride` (scenarios keep
  widths of at least 500 pt for consistency).
- The engine's dylib and `nuc-css` are built from the working tree.

## Tailwind parity: values, not pixels

Every class of Tailwind's own list, an arbitrary value of every functional utility that takes one, and every variant
are compiled by Tailwind and then by nucss. What compiles is laid out and painted in Chrome and in the engine.
Compared: frames, as above, and paint values, Chrome's `getComputedStyle` against the records the engine sends a
native painter.

```sh
scripts/build-compiler-wasm.sh            # the compiler the bundler plugin uses, in process
scripts/link-package-deps.sh              # Tailwind at the version packages/tailwind pins
cargo build -p nuc-paint-dump             # the engine's paint records as JSON
conformance/build-providers.sh

cd conformance/css
bun test values.test.ts                   # the value model
bun tailwind.ts                           # summary; build/tailwind-report.md and .json (about 20 s)
bun tailwind.ts --filter rounded --details
bun tailwind.ts --filter border --dump border-dashed      # both sides as read, for one class
bun tailwind.ts --out ../../docs/TAILWIND-PARITY.md       # the committed table
```

### The parts

- **`tailwind/census.ts`**: what is checked, taken from Tailwind itself. The class list; one probe `root-[value]`
  per functional root and value type, kept when Tailwind writes CSS for it and Chrome takes the declaration; one
  probe `<variant>:bg-red-500` per variant form. A class's family is Tailwind's utility root, or for a static
  utility the property it sets.
- **`tailwind/fixtures.ts`**: the element tree a class is tried in, chosen by the properties its CSS declares. A
  flex-item property is tried in a flex container, an inset on a positioned box, a text property on a text,
  anything else on a sized box. A class that only sets a custom property (`ring-red-500`) or a dependent one
  (`border-red-500`) is tried with the class that makes it show (`ring-2`, `border-4`).
- **`cdp.ts`, `tailwind/browser.ts`**: Chrome over the DevTools protocol, many fixtures on one page. The window's
  size, the color scheme and reduced motion are emulated, the pointer is a finger (`hover: none`), and states are
  forced (`:hover`, `:active`, `:focus`).
- **`engine.ts`**: the engine, also as its own painter. `crates/nuc-paint-dump` turns each node's paint buffer into
  JSON with the engine's own decoder.
- **`values.ts`**: the values of both sides in one form, and their comparison. Colors as numbers in the color space
  they were sent in, clipped as a browser clips; radii as used; shadows; filters; the four transform properties as
  one matrix with its origin; text styles. Initial values are left out on both sides.
- **`tailwind.ts`**: the run and the report.

`values.ts` reads nothing of Chrome's process or the engine's library, and `build/tailwind-expected.json` holds
every fixture as Chrome laid it out and painted it. A check inside an app can reuse both without a browser.

### Outcomes

What a class can be is listed at the top of `tailwind.ts`. Two outcomes are not verdicts:

- `unobserved`: the fixture looks the same in Chrome with and without the class, so there is nothing to compare.
  Examples: `cursor-pointer`, `transition`, `mr-4` in a block wider than its box.
- `uncompared`: the class shows in Chrome in a value that has no common form: gradients and masks.

Each bare fixture is itself compared between Chrome and the engine. One that differs is named at the top of the
report, because every class tried in it is suspect.

### Variants

Variants are tried in three environments: 800 × 600 light; 1600 × 900 dark with reduced motion; 400 × 900. Each runs
with and without forced states, on elements in every structural position (first, middle with a child, last, an
empty only child), inside a `group` and after a `peer`. A condition is therefore met in one run and not in another.

### Limits

- Gradients (`background-image`) and masks are not compared. `transform-origin` is compared only when the node has a
  transform. `text-indent` in percent, `clip-path` and font families are not compared at all.
- A text's frame is not compared, because its size is the platform's measurement. Its styles are.
- `:disabled`, `:checked`, `:invalid` and the other states of form controls cannot be forced on a `<div>`, and the
  harness sets no contrast preference in the engine. Those variants are `unobserved`.
- `hover:` is `unobserved` by design: Tailwind writes it inside `@media (hover: hover)`, which is false for a finger
  in both worlds.
- A class is `equal` in the fixtures it was tried in, not in every context an app can put it in.

## Paint checks

`bun paint-chrome.ts [--filter <name>]`: each check is a page, a probe in the page, and the value the engine's own
test asserts. A check whose value in Chrome differs from that expectation fails the run.

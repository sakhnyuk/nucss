# Layout performance

What a first layout costs inside the engine: how many times each layout algorithm runs on a node, how many times
each text is measured, where every call comes from, and what keeps the counts low. For contributors who change the
layout code or the Taffy fork. Timings and the benchmark itself are in [BENCH.md](BENCH.md).

Two terms:

- A **run** is one execution of a layout algorithm on a node. A **size run** computes only the node's size, and a
  **layout run** also places its children. One layout asks a node several questions, so a node has several runs.
- A **measure callback** is one call of a view's native measure function, like Yoga's `measure` function of a
  React Native `<Text>`. It shapes text, so it is the most expensive single step.

## The call log

```sh
scripts/nuc-bench explain cards-css/1000 card0
```

`explain <scenario> <node label>` prints every layout call and every measurement in one node's subtree during the
scenario's first layout, as a call tree. Each call shows:

- the inputs as the parent's algorithm asked them;
- the inputs after the engine's own adjustments (`→ fitted`): a min-content height is asked as max-content, and a
  node without CSS gets Yoga's `FitContent` bound;
- how it was answered: by Taffy's layout cache, by a size kept under another height bound (`bounded`, Yoga's
  rule), or by the algorithm that ran.

A measurement shows its constraints in NitroUI's modes (undefined, exactly, at-most) and whether it was a callback
or an earlier measurement reused. The log is part of the engine's trace (`crates/nucss-engine/src/trace.rs`),
compiled only with the `trace` feature.

## A card's first layout

The card is the one every speed check uses (`conformance/bench/cards.ts`): a row that holds a 40 × 40 avatar, a
column with `flex: 1` that holds a title and a subtitle, and on every third card a badge.

### With classes (`cards-css`)

| Node | Runs | Where they come from |
|---|---|---|
| card | 1 | Laid out speculatively in the list column's Step E (`known.height = None`), then reused via a semantic cache hit when the list's final pass supplies its own height. |
| column | 1 | Laid out speculatively in the card row's hypothetical cross-size pass, then reused via a semantic cache hit in the card's final pass. |
| avatar, badge | 1 | Its layout. Its automatic minimum main size is bounded by its flex basis and never forced during sizing, so it has no size run. |
| text | 2, with 1 measure callback | Its size run measures its height at the column's width. Its layout run has known dimensions and no scroll container above it, returning early without a callback. |

1000 cards: 0 flex size runs and 2,001 flex layout runs (1,000 cards + 1,000 columns + 1 list), 2,000 leaf size runs
and 3,334 leaf layout runs, 2,000 measure callbacks. Semantic cache hits answer all 2,000 final-pass lookups on `card`
and `column`.

### With NitroUI's `layout` prop (`cards-props`)

The same tree without CSS is laid out with NitroUI's semantics, which are Yoga's. Every max-content question
becomes a question under the parent's definite inner size (`Run::fit_to_parent`). No two levels ask the same
question, so Taffy's size cache never hits. `Node::bounded` answers the repeats instead: Yoga's rule that a size
computed under one bound is reused under another bound it still fits.

| Node | Runs | Where they come from |
|---|---|---|
| column (`flexGrow: 1`) | 3 | Its content width, bounded to the card's inner width. Its height at its flexed width. Its layout. `bounded` answers the repeats in the card's layout run. |
| text | 3 measure callbacks | Its height at the bound width. Its width. Its height at the column's final width. Its layout run skips re-measuring when no scroll container above it needs overflow. |

1000 cards: 3,001 flex size runs and 2,002 flex layout runs, 6,000 leaf size runs and 3,334 leaf layout runs,
5,000 sizes reused by `bounded`, 6,000 measure callbacks.

Both sets of totals are counters of the traced build, printed under the phase table of a scenario's first layout
(`scripts/nuc-bench --filter cards`).

## What keeps the counts and the cost low

### Conditional scrollable overflow and leaf layout measurement

Only a `ScrollView` (a node with an anonymous `ScrollViewContent` child) reads `Layout::scrollable_overflow_rect`.
`Run` propagates `needs_scrollable_overflow` down the layout recursion from any `ScrollView`, stopping at nested
scroll containers, nodes where neither axis is `overflow: visible` (for example `overflow: clip`), and containment
that traps scrollable overflow (`contain: paint`). Taffy's layout algorithms (`flexbox`, `block`,
`grid`, `oof`, `leaf`) skip scrollable overflow computation whenever `needs_scrollable_overflow` is false.

`taffy::Cache` records `FINAL_HAS_OVERFLOW` on its `PerformLayout` entry. A cached `PerformLayout` result computed
without overflow misses whenever a later layout needs overflow (for example, after toggling `overflow: hidden` to
`visible` inside a `ScrollView` or reparenting a subtree into one), while a result computed with overflow satisfies
both modes.

In `compute_leaf_layout_with_overflow` (`vendor/taffy/src/compute/leaf.rs`), when `needs_overflow` is false, both
width and height are already known, and `has_styles_preventing_being_collapsed_through` holds, `PerformLayout` returns
early without calling `measure_function`. This removes the redundant post-sizing measure call on leaves outside scroll
containers for both `Text` and NitroUI's own `Label` (lowering `cards-props` from 4 to 3 measure callbacks per text).

Inside a `ScrollView`, where `needs_overflow` is true, Taffy's leaf algorithm still asks a measured leaf for its
content size in its laid-out box (`at-most W × at-most H`). The engine answers that question without a second
callback (`as_wide` in `crates/nucss-engine/src/layout.rs`) when all of this holds:

- The view tells the engine its min-content width (`nuc_node_set_min_content`). nucss's `Text` does, on iOS and
  on Android.
- It is the node's layout run and its box is known.
- An earlier measurement was made exactly `W` wide, and its height fits the box's height.

The rule relies on one property of NitroUI's label: it has the same height at most `W` wide as exactly `W` wide.
That is true of text and not of every measure function (an image scaled to its width breaks it), so the rule is
limited to views that tell their min-content width. NitroUI's own `Label` is measured again inside a `ScrollView`.

### The `layout` prop: sizes reused across parent heights

Inside a card's layout run the column's parent size has a height that it did not have in the card's size run.
Taffy reads a node's parent size only for the node's own size, limits, padding and border. A node whose `height`,
`min-height` and `max-height` are lengths or `auto` therefore cannot depend on its parent's height, and `bounded`
reuses its size across the two questions. This saves two flex size runs per card in `cards-props`.

### Paint after layout: only the radii

Some paint values depend on the node's laid-out box. When the only such value of a node is its `border-radius`,
the engine keeps the paint it computed before layout and writes the used radii into it
(`css_paint::with_radii_for_size`). It does not compute the node's visual properties a second time.

### `Node` is 464 bytes (`CssNode` 88 B, `taffy::Cache` 128 B)

The engine creates a node for every view, so a node's size is paid at every creation and in the memory a tree
holds: 5,336 nodes take 2.48 MB. Inline storage holds only the fields every node needs, while rare or sparse data is
interned, shared, or boxed on demand:

- `taffy::Cache` (128 B with `content_size`, 2 cache lines) keeps the `PerformLayout` entry (including block
  `top_margin`/`bottom_margin` sets so block layouts avoid heap allocations) and 2 `ComputeSize` entries inline;
  bubbled out-of-flow candidates and last baseline spill into a lazy `FinalExtras` box, and `ComputeSize` slots
  `2..9` with their `Cell<u16>` clock-eviction bitmask spill into a lazy `OverflowMeasures` box. `clear()` is O(1).
- `CssNode` (88 B) stores a 4-byte `ClassListId` interned in `Engine::class_interner` (eliminating per-node `String`
  allocations), shares `Cascaded::list` via `Option<Rc<PaintList>>` (with `Rc::ptr_eq` skip and copy-on-write
  `Rc::make_mut`), shares a thread-local empty `Vars` until a node declares custom properties, keeps `paint_input`
  inline, packs flags and `ContainerType` into a `u32`, moves pending paint updates into `Engine::paint_pending`,
  computes ancestor bloom filters on the fly during restyle instead of storing 64 bytes per node, and moves
  attributes, `calc()` handles, inline paint, motion, container queries, and `order` into a lazy `RareCss` box.
- `Node` packs its flags (including `SPECULATION_FAILED`) into a `u8`, keeps compact `taffy::LayoutStyle` (160 B) in
  `Option<Box<LayoutStyle>>`, keeps Yoga's `fit` and `bounded` history in a separate `Option<Box<YogaExtras>>`, boxes
  native measure callbacks and their 2 inline + overflow measurement cache in `Option<Box<MeasureState>>`, and boxes
  `effective`, `hoisted`, `detailed`, `ordered`, and `delivered_rtl_scroll_x` in `Option<Box<RareNode>>`.

### Compact `taffy::LayoutStyle` (160 B) and fast-path Flexbox

- **`taffy::LayoutStyle` (`vendor/taffy/src/style/{flags,layout_style}.rs`):** stores `StyleFlags(u32)`, pre-resolved
  `f32` `padding`/`border`/`margin`/`gap`, inline dimensions, and an `Option<Box<RareStyle>>` for Grid tracks, relative
  insets, `aspect-ratio`, scrollbars, and non-pixel spacing (while `margin: auto` is packed into 4 bits of `StyleFlags`
  so `margin: 0 auto` allocates nothing). `CoreStyle::resolved_*` and `FlexboxContainerStyle::resolved_gap` return the
  pre-resolved `f32` values directly when the corresponding `SIMPLE_*` flag is set, and `StyleFlags::NO_PERCENT_HEIGHT`
  replaces per-field height checks in O(1). `LayoutStyle::apply_prop` updates common pixel/enum properties in place
  without round-tripping through `taffy::Style`.
- **Specialized LTR single-line fast paths (`vendor/taffy/src/compute/flexbox_fast.rs`):** handles common
  `SIMPLE_FLEX_CONTAINER` / `SIMPLE_FLEX_ITEM` non-wrapping LTR rows (up to 16 items on the stack using a compact
  `FastRowItem`) and columns (streaming `ComputeSize` in O(1) memory and inline `FastColBuf` on `PerformLayout`) with
  bit-identical f32 arithmetic, falling back to `flexbox.rs` on any unsupported feature or flexing column.

### Speculative single-pass `PerformLayout` and semantic cache hits

In CSS flex trees (when `any_non_css_attached()` is false and outside `measure_basis` / `size_containment`), a flex
container running `PerformLayout` speculatively issues `RunMode::PerformLayout` (instead of `ComputeSize`) for an
eligible container child whose width is already finalized and whose height is not yet known:

- in a non-wrapping column's Step E (`determine_flex_base_size` and `try_compute_simple_column`) when the child will not
  flex its height;
- in a row's hypothetical cross-size pass (`determine_hypothetical_cross_size` and `try_compute_simple_row`) when the
  child is not stretched across multiple siblings and does not participate in baseline alignment.

Every layout algorithm sets `LayoutOutput::depended_on_indefinite_height` (packed in existing padding bytes of
`LayoutOutput`) whenever an indefinite-height `PerformLayout` result depended on `known_dimensions.height` being
`None`/indefinite, `parent_size.height`, `available_space.height`, wrapping, 1-ULP cross/main rounding, measure leaves,
negative vertical margins, grid/float layout, or unclaimed bubbling out-of-flow candidates (own hoisted OOF containers
remain eligible; CSS text measure callbacks are assumed height-idempotent under `AtMost`, matching available-height
canonicalization). `Cache::get_with_options` records `FINAL_DEP_INDEFINITE_HEIGHT` and `FINAL_KNOWN_HEIGHT_WAS_NONE`
(only when `known_dimensions.width.is_some()`) in `Cache::flags` and serves a semantic cache hit when the parent's
final layout pass supplies `known_dimensions.height == Some(self.final_size.height)` with matching width, width
definiteness, `parent_size.width`, `CacheMode`, and `needs_overflow`.

To prevent exponential `2^D` re-speculation on deep trees with a percentage-height leaf at the bottom, speculative
`PerformLayout` results are also dual-stored into `Cache`'s `measure_entries` (`axis = Both`) and any node whose
indefinite-height `PerformLayout` marks itself dependent or misses a semantic hit sets `Node::FLAG_SPECULATION_FAILED`
(persisting across solves until `mark_dirty` / `cache_clear`), dropping subsequent probes on that node to `ComputeSize`
(O(1) hits in `measure_entries`).

### Hash maps keyed by node address

The engine's maps use css-match's `FxHasher`, not the standard library's SipHash. The hasher rotates its state in
`finish`. A hash table takes its bucket from the low bits of the hash, and the low bits of an aligned address
multiplied by a constant are zero: without the rotation 1024 node addresses reach 32 of 1024 buckets, with it 410.

### Available height canonicalized before the size cache

In `compute_node` (`crates/nucss-engine/src/layout.rs`), a CSS container with children whose height is not known,
whose available height is definite, and whose own `height`/`min-height`/`max-height` are length or `auto`
(`!height_reads_parent`) canonicalizes the cached input's `available_space.height` to `MaxContent` when it is a
`Block`, `FlowRoot`, or non-wrapping CSS `Flex` column whose layout children follow CSS. None of those algorithms read
`available_space.height` (and gating on `!height_reads_parent` ensures Taffy's size cache, which ignores
`parent_size.height`, never aliases calls with different definite parent heights or sizing keywords), so the size
computed under an open height answers the layout pass's definite-height question directly from Taffy's cache. Leaves,
grids, flex rows, wrapping flex columns, percentage/calc/keyword-height containers, and non-CSS trees keep their
definite available height.

### Deferred automatic minimum main size and Step E reuse

In `vendor/taffy/src/compute/flexbox.rs`, `determine_flex_base_size` avoids redundant `min-content` probes in two
general CSS cases:

- When a flex column measures an item in Step E and the tree reports `block_axis_min_equals_max() == true` (as
  `nucss-engine`'s `Run` does for horizontal writing mode), the Step E measurement is reused directly as
  `min_content_main_size`.
- When an item has `min-*: auto` and its upper bound `min(specified_main_size, transferred_max_size)` is at most its
  `flex_basis`, the automatic minimum main size cannot exceed `flex_basis` and cannot change `hypothetical_inner_size`.
  It is flagged `LAZY_MIN_MAIN` and computed on demand only if intrinsic container sizing or flex shrinking drops the
  target size below that upper bound.

### Zero-allocation single-line flex layout and scratch pooling

In `vendor/taffy/src/compute/flexbox.rs`, `FlexLines` stores a single flex line inline (`Single([FlexLine; 1])`) and
allocates a `Vec` only when wrapping produces multiple lines. `FlexItemsScratch` draws `Vec<FlexItem>` buffers from a
bounded thread-local LIFO pool (at most 24 buffers of capacity up to 64) and clears them on drop, eliminating per-call
heap allocations across recursive flex layouts. `FlexItem` packs its boolean flags into a `u16` bitfield
(`FlexItemFlags`) and shares container box resolution across `compute_flexbox_layout` and `compute_constants` (and
analogously across `compute_block_layout` and `compute_inner` in `block.rs`).

### Skipping work absent from the tree

- **Non-CSS fit tracking:** `NON_CSS_ATTACHED` (`crates/nucss-engine/src/node.rs`) tracks attached nodes that do not
  follow CSS. When it is zero, pure-CSS trees skip Yoga's `fit_to_parent` and `record_fit` in O(1).
- **Empty out-of-flow and `display: none` passes:** `flexbox.rs` and `block.rs` record whether any child is
  out-of-flow or hidden and whether any descendant bubbled out-of-flow candidates, skipping OOF collection,
  `compute_oof_layout`, and `hidden_layout` passes when empty.
- **Measureless leaves and conditional overflow:** `compute_leaf_layout_with_overflow`
  (`vendor/taffy/src/compute/leaf.rs`) computes `scrollable_overflow_rect` only on `RunMode::PerformLayout` when
  `needs_overflow` is true and returns early on known-size leaves when `!needs_overflow` and
  `has_styles_preventing_being_collapsed_through`. `measure_leaf` takes a direct path for leaves without a measure
  callback.

## Two layout passes in one solve

`nuc-bench` reports two layout passes and one solve for "restyle all (sheet reloaded)" and "window resize". The
first pass is the engine's own: `nuc_set_stylesheet` and `nuc_set_environment` lay out every root themselves,
because NitroUI's renderer does not know that a stylesheet or the environment changed. The second pass is the
host's `NLSolve` that follows. It finds nothing to do, and its cost is a walk that stops at the root.

## Known costs

| Cost | Where | Why it stays |
|---|---|---|
| 3 measure callbacks per text | `cards-props`, NitroUI's own `Label` | Yoga's bound makes every level ask under a bound of its own. |
| The flex algorithm's own time | About 40 % of `cards-css/1000`'s traced first layout | It is Taffy's flexbox pass (`compute_preliminary` and item sizing). |

## How it is tested

| What | By |
|---|---|
| The runs and measure callbacks of the tables above | `crates/nucss-engine/tests/calls.rs`, on a list of three cards. A change that lowers a count changes the test. |
| The size of `Node` | `crates/nucss-engine/tests/size.rs`. |
| Non-CSS tracking, cache/overflow, and hot-path CSS invariants | `crates/nucss-engine/tests/non_css_tracking.rs`, `crates/nucss-engine/tests/cache_and_overflow.rs`, `crates/nucss-engine/tests/hotpath_invariants.rs`, and `vendor/taffy`'s unit tests. |
| A reuse rule changes no frame | `scripts/nuc-bench verify`: every replayed frame is bit-equal to the recorded one. |
| The label property behind the text rule | `bench/harness/measure.harness.tsx`, on iOS and Android: the label's own measure function called both ways at five widths. |
| The radii written into earlier paint | A css-paint test: equal to the full computation for 8 declaration sets at 5 sizes. |

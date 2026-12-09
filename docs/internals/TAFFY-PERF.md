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
| card | 2 | Its size as an item of the list's column. Its layout. |
| column | 2 | Its height in the card's size run, reused in the card's layout run after canonicalizing the definite available height to max-content. Its layout. |
| avatar, badge | 1 | Its layout. Its automatic minimum main size is bounded by its flex basis and never forced during sizing, so it has no size run. |
| text | 2, with 1 measure callback | Its size run measures its height at the column's width. Its layout run asks for its content size, answered without a callback. |

1000 cards: 2,000 flex size runs and 2,001 flex layout runs, 2,000 leaf size runs and 3,334 leaf layout runs,
2,000 measure callbacks. Taffy's size cache answers 3,000 questions and misses 4,000.

### With NitroUI's `layout` prop (`cards-props`)

The same tree without CSS is laid out with NitroUI's semantics, which are Yoga's. Every max-content question
becomes a question under the parent's definite inner size (`Run::fit_to_parent`). No two levels ask the same
question, so Taffy's size cache never hits. `Node::bounded` answers the repeats instead: Yoga's rule that a size
computed under one bound is reused under another bound it still fits.

| Node | Runs | Where they come from |
|---|---|---|
| column (`flexGrow: 1`) | 3 | Its content width, bounded to the card's inner width. Its height at its flexed width. Its layout. `bounded` answers the repeats in the card's layout run. |
| text | 4 measure callbacks | Its height at the bound width. Its width. Its height at the column's final width. Its content size in its box. |

1000 cards: 3,001 flex size runs and 2,002 flex layout runs, 6,000 leaf size runs and 3,334 leaf layout runs,
5,000 sizes reused by `bounded`, 8,000 measure callbacks.

Both sets of totals are counters of the traced build, printed under the phase table of a scenario's first layout
(`scripts/nuc-bench --filter cards`).

## What keeps the counts and the cost low

### Texts: one measurement answers both questions

Taffy's leaf algorithm asks a measured leaf twice. The size run asks for its height at a known width
(`exactly W × undefined`). The layout run asks again with nothing known and the leaf's box as the available space
(`at-most W × at-most H`), for the content size that scrollable overflow is computed from. Yoga has no second
question, and Yoga's reuse rule, which NitroUI's measure functions are written against, cannot answer an at-most
question from an exactly one.

The engine answers the second question itself (`as_wide` in `crates/nucss-engine/src/layout.rs`) when all of this
holds:

- The view tells the engine its min-content width (`nuc_node_set_min_content`). nucss's `Text` does, on iOS and
  on Android.
- It is the node's layout run and its box is known.
- An earlier measurement was made exactly `W` wide, and its height fits the box's height.

The rule relies on one property of NitroUI's label: it has the same height at most `W` wide as exactly `W` wide.
That is true of text and not of every measure function (an image scaled to its width breaks it), so the rule is
limited to views that tell their min-content width. NitroUI's own `Label` is measured twice.

### The `layout` prop: sizes reused across parent heights

Inside a card's layout run the column's parent size has a height that it did not have in the card's size run.
Taffy reads a node's parent size only for the node's own size, limits, padding and border. A node whose `height`,
`min-height` and `max-height` are lengths or `auto` therefore cannot depend on its parent's height, and `bounded`
reuses its size across the two questions. This saves two flex size runs per card in `cards-props`.

### Paint after layout: only the radii

Some paint values depend on the node's laid-out box. When the only such value of a node is its `border-radius`,
the engine keeps the paint it computed before layout and writes the used radii into it
(`css_paint::with_radii_for_size`). It does not compute the node's visual properties a second time.

### `Node` is 1,120 bytes

The engine creates a node for every view, so a node's size is paid at every creation and in the memory a tree
holds: 5,336 nodes take 6.0 MB. Data that few nodes have is kept out of line:

- `taffy::Style` of the `layout` prop (552 bytes) is allocated when a prop is first set. A node without props
  reads one shared default.
- `effective`, the style that a `layout`-prop item with an `aspectRatio` gets inside a flex line (552 bytes), is
  boxed.
- The list of out-of-flow boxes a node contains and the `order` list are allocated on first use.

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
- **Measureless leaves and `ComputeSize` overflow:** `compute_leaf_layout` (`vendor/taffy/src/compute/leaf.rs`)
  computes `scrollable_overflow_rect` only on `RunMode::PerformLayout`, and `measure_leaf` takes a direct path for
  leaves without a measure callback.

## Two layout passes in one solve

`nuc-bench` reports two layout passes and one solve for "restyle all (sheet reloaded)" and "window resize". The
first pass is the engine's own: `nuc_set_stylesheet` and `nuc_set_environment` lay out every root themselves,
because NitroUI's renderer does not know that a stylesheet or the environment changed. The second pass is the
host's `NLSolve` that follows. It finds nothing to do, and its cost is a walk that stops at the root.

## Known costs

| Cost | Where | Why it stays |
|---|---|---|
| 4 measure callbacks per text | `cards-props`, NitroUI's own `Label` | Yoga's bound makes every level ask under a bound of its own. |
| The flex algorithm's own time | About 40 % of `cards-css/1000`'s traced first layout | It is Taffy's flexbox pass (`compute_preliminary` and item sizing). |

## How it is tested

| What | By |
|---|---|
| The runs and measure callbacks of the tables above | `crates/nucss-engine/tests/calls.rs`, on a list of three cards. A change that lowers a count changes the test. |
| The size of `Node` | `crates/nucss-engine/tests/size.rs`. |
| Non-CSS tracking and hot-path CSS invariants | `crates/nucss-engine/tests/non_css_tracking.rs`, `crates/nucss-engine/tests/hotpath_invariants.rs`, and `vendor/taffy`'s unit tests. |
| A reuse rule changes no frame | `scripts/nuc-bench verify`: every replayed frame is bit-equal to the recorded one. |
| The label property behind the text rule | `bench/harness/measure.harness.tsx`, on iOS and Android: the label's own measure function called both ways at five widths. |
| The radii written into earlier paint | A css-paint test: equal to the full computation for 8 declaration sets at 5 sizes. |

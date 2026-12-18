# Taffy: nucss's fork

This folder is nucss's maintained fork of [Taffy](https://github.com/DioxusLabs/taffy), forked from `taffy 0.16.1`
(upstream commit `d0ab9cf7`, tag `v0.16.1`). All layout fixes and performance work live directly in `vendor/taffy/src/`
in this repository. The root `Cargo.toml` depends on this folder by path.

| What | Details |
|---|---|
| Upstream base | the crate `taffy 0.16.1` as published on crates.io, from upstream commit `d0ab9cf7` (tag `v0.16.1`, see `.cargo_vcs_info.json`) |
| License | MIT, "Copyright (c) 2018 Visly Inc., Copyright (c) 2026 Taffy Authors". [LICENSE](LICENSE) is upstream's file at `v0.16.1`; the published crate does not include it |
| Added here | this file, `LICENSE`, and upstream's `rustfmt.toml` at `v0.16.1` |
| Not used by the build | `Cargo.toml.orig` and `Cargo.lock`, which are the published files. `Cargo.toml` is the published, normalised manifest |

The folder is excluded from the root Cargo workspace so upstream's formatting (`rustfmt.toml`) and crate features stay
self-contained. Run Taffy's own unit tests directly with:

```sh
cargo test --manifest-path vendor/taffy/Cargo.toml --lib
```

## CSS conformance changes over upstream `v0.16.1`

Each change below is confirmed against Chrome (via Taffy's `gentest` fixtures or nucss's
[Chrome harness](../../conformance/css/README.md)):

| Change | What it does | Evidence from Chrome | Upstream |
|---|---|---|---|
| aspect-ratio-hypothetical-cross-size | A row item with `aspect-ratio` and an automatic height takes its hypothetical height from its flexed width | 11 fixtures | [#804](https://github.com/DioxusLabs/taffy/issues/804); complements pull request #1081 |
| column-intrinsic-main-size | A column without a height is sized from its items' hypothetical main sizes | 9 fixtures | [#1299](https://github.com/DioxusLabs/taffy/issues/1299), case 2 |
| intrinsic-main-size-max-clamp | An item's intrinsic contribution is clamped by its flex basis, then by its max and min sizes | 7 fixtures | related to [#1424](https://github.com/DioxusLabs/taffy/issues/1424) |
| stretched-size-padding-floor | A stretched item's cross size and a flex container's known main size are floored by padding and border | 6 fixtures | not reported |
| aspect-ratio-automatic-minimum | A size transferred through `aspect-ratio` into an axis with `min-*: auto` is floored by the content in that axis, for blocks, flex containers and flex items | 28 fixtures | open upstream: #1184 (a block's own size only), #1346 |
| flex-automatic-minimum-transferred-size | A flex item's automatic minimum main size includes the size its ratio transfers from its definite cross size | 14 fixtures | not reported |
| block-scroll-overflow-last-margin | A block scroll container's scrollable overflow reaches its last in-flow child's bottom margin, then its bottom padding | `conformance/css`: `scroll/block-flow`, `scroll/block-last-margin` | not reported |
| aspect-ratio-limits-ratio-axis-only | With `aspect-ratio`, only the ratio-determining axis's `min-*` / `max-*` transfer into the other axis; a leaf's given height is not floored by the ratio after `max-height` | `conformance/css`: `aspect-ratio/*`; 8 fixtures | #1418, items 1–2; the case of #1346's second commit |
| flex-basis-cross-size-keyword | A flex item whose cross size is a sizing keyword is measured for its flex base size under that keyword's constraint, not stretched to the line | `conformance/css`: `sizing/width-keywords-in-flex-column`; 1 fixture | not reported |
| leaf-measure-content-box | A leaf's measure function gets the leaf's size as its content box, without padding, border and scrollbar gutter | `conformance/css`: `sizing/padded-text-wraps-in-content-box`; 1 fixture | not reported |
| calc-indefinite-basis | A `calc()` that does not read its percentage basis resolves when the basis is indefinite | `conformance/css`: `sizing/calc-size-in-auto-height-parent`, `interpolate-size/height-to-auto-in-auto-parent` | not reported |
| calc-size-content-based | A `calc-size()` of `auto` or a content keyword is not a definite size, as `auto` is not. The tree says which values these are: `LayoutPartialTree::calc_is_content_based` | `conformance/css`: `sizing/calc-size-flex-item-automatic-minimum`, `sizing/calc-size-auto-is-no-percentage-basis` | not reported |
| calc-size-auto-alignment | Flex and grid evaluate `calc-size(auto, …)` with the item's auto size in its flex line or grid area. Margins and box sizing affect the auto basis. Percentages retain their containing block basis. | `conformance/css`: `sizing/calc-size-flex-*`, `sizing/calc-size-grid-*` | not reported |

Known upstream gaps not yet fixed:

- With `box-sizing: content-box` and padding, Chrome applies the ratio to the content box and Taffy 0.16 does not
  (upstream #1347). A `flex-grow: 1; aspect-ratio: 4; padding-top: 40px` item in a 100px row is 65 high in Chrome and
  40 in Taffy.
- Size keywords in `min-*` / `max-*` (upstream #1215, #1237).

## Performance changes over upstream `v0.16.1`

- Compact single-threaded `Cache` (`src/tree/cache.rs`, 128 B with `content_size`): stores the `PerformLayout` entry (including collapsible block margins) inline with rare OOF candidates and last baseline in a lazy `FinalExtras` box, and 2 `ComputeSize` entries inline (spilling slots `2..9`, `next_measure_entry`, and the `Cell<u16>` clock-eviction bitmask into a lazy `OverflowMeasures` box), with O(1) `clear()`, no atomics, `Cache::get_size`, by-reference `store_with_options_ref` / `CacheTree::cache_store_ref`, `FINAL_HAS_OVERFLOW` gating, `FLAG_FINAL_PARENT_H_FREE` (ignoring `parent_size.height` on known-size `PerformLayout` hits when height does not read parent and no OOF candidates bubble), and semantic indefinite-height hits (`FINAL_DEP_INDEFINITE_HEIGHT`, `FINAL_KNOWN_HEIGHT_WAS_NONE`, `get_with_options`/`store_with_options`, and dual-store into `measure_entries`).
- Compact `LayoutStyle` and `StyleFlags` (`src/style/{flags,layout_style}.rs`, 160 B vs 552 B `Style`): precomputes `StyleFlags(u32)` and `f32` `padding`/`border`/`margin`/`gap`, packs `margin: auto` into 4 flag bits, boxes Grid/rare fields into `Option<Box<RareStyle>>`, and exposes `CoreStyle::resolved_*`, `FlexboxContainerStyle::resolved_gap`, and atomic `LayoutStyle::apply_prop`.
- Pass-scoped `FlexScratch` and specialized single-line flexbox fast paths (`src/compute/flexbox_fast.rs`): uses pass-scoped `FlexScratch` buffers (`LayoutFlexboxContainer::{flex_scratch_mut, push_child_ids_to_scratch}`) across both `flexbox.rs` and `flexbox_fast.rs`, supporting arbitrary child counts, both LTR and RTL (`direction: rtl`), flexing columns (`flex-grow` / `flex-shrink` with `LAZY_MIN_MAIN`), and unknown-width columns (`known_dimensions.width == None`) with bit-identical f32 arithmetic.
- Direct size queries (`LayoutPartialTree::compute_child_size`) and non-CSS Step E sizing (`LayoutFlexboxContainer::stretch_in_unknown_cross`): lets `ComputeSize` callers return `Size<f32>` directly without copying `LayoutOutput`, and lets non-CSS flex containers with an unknown cross size keep `FitContent` cross sizing during Step E and intrinsic probing without affecting CSS containers.
- Speculative indefinite-height `PerformLayout` (`LayoutFlexboxContainer::{allow_speculative_layout, can_speculate_child}`, `LayoutPartialTree::child_is_measure_leaf`, `LayoutOutput::depended_on_indefinite_height`): lets flex containers run a single `PerformLayout` pass on eligible children in Step E (columns) and hypothetical cross sizing (rows) and reuse it via a semantic cache hit in the final layout pass, with conservative propagation across `flexbox`, `flexbox_fast`, `block`, `leaf`, `grid`, and `oof`.
- Conditional scrollable overflow (`LayoutPartialTree::needs_scrollable_overflow`, `compute_leaf_layout_with_overflow`, and gating across `flexbox.rs`, `flexbox_fast.rs`, `block.rs`, `grid/{mod,alignment}.rs`, `oof.rs`, `leaf.rs`): skips `scrollable_overflow_rect` computation and redundant `PerformLayout` leaf `measure_function` calls on known-size leaves when no ancestor scroll container needs overflow.
- Single-line inline `FlexLines`, packed `FlexItemFlags`, deferred automatic minimum main size (`LAZY_MIN_MAIN`), and horizontal-mode block-axis Step E reuse (`src/compute/flexbox.rs`, `src/compute/block.rs`).

## Verification

Changes to `vendor/taffy/src/` are verified with:

1. `cargo test --manifest-path vendor/taffy/Cargo.toml --lib`
2. `cargo test --workspace`
3. `scripts/nuc-bench verify` (100% bit-equal replay across Chrome, M1, Tailwind and cards fixtures)

# Taffy: nucss's fork

This folder is [Taffy](https://github.com/DioxusLabs/taffy) 0.16.1, the layout library of nucss's engine, with twelve
patches. Each patch is confirmed against Chrome. The root `Cargo.toml` depends on the folder by path.

| What | Details |
|---|---|
| Upstream | the crate `taffy 0.16.1` as published on crates.io, from upstream commit `d0ab9cf7` (tag `v0.16.1`, see `.cargo_vcs_info.json`) |
| License | MIT, "Copyright (c) 2018 Visly Inc., Copyright (c) 2026 Taffy Authors". [LICENSE](LICENSE) is upstream's file at `v0.16.1`; the published crate does not include it |
| Added here | this file, `LICENSE`, `patches/`, `check-clone.sh`, and upstream's `rustfmt.toml` at `v0.16.1` |
| Not used by the build | `Cargo.toml.orig` and `Cargo.lock`, which are the published files. `Cargo.toml` is the published, normalised manifest |

The folder is excluded from the workspace: no workspace lints or tests apply, and `cargo fmt` uses upstream's
settings. Taffy's own tests run in the fork's branches, not here.

## Patches

Applied in this order to `src/` of the published crate. The text at the top of each patch file explains the change,
with the case that was wrong and Chrome's numbers. The branch of a patch is `fix/<its name>`.

| Patch | What it changes | Evidence from Chrome | Upstream |
|---|---|---|---|
| [0001](patches/0001-aspect-ratio-hypothetical-cross-size.patch) aspect-ratio-hypothetical-cross-size | A row item with `aspect-ratio` and an automatic height takes its hypothetical height from its flexed width | 11 fixtures | [#804](https://github.com/DioxusLabs/taffy/issues/804); complements pull request #1081 |
| [0002](patches/0002-column-intrinsic-main-size.patch) column-intrinsic-main-size | A column without a height is sized from its items' hypothetical main sizes | 9 fixtures | [#1299](https://github.com/DioxusLabs/taffy/issues/1299), case 2 |
| [0003](patches/0003-intrinsic-main-size-max-clamp.patch) intrinsic-main-size-max-clamp | An item's intrinsic contribution is clamped by its flex basis, then by its max and min sizes | 7 fixtures | related to [#1424](https://github.com/DioxusLabs/taffy/issues/1424) |
| [0004](patches/0004-stretched-size-padding-floor.patch) stretched-size-padding-floor | A stretched item's cross size and a flex container's known main size are floored by padding and border | 6 fixtures | not reported |
| [0005](patches/0005-aspect-ratio-automatic-minimum.patch) aspect-ratio-automatic-minimum | A size transferred through `aspect-ratio` into an axis with `min-*: auto` is floored by the content in that axis, for blocks, flex containers and flex items | 28 fixtures | open upstream: #1184 (a block's own size only), #1346 |
| [0006](patches/0006-flex-automatic-minimum-transferred-size.patch) flex-automatic-minimum-transferred-size | A flex item's automatic minimum main size includes the size its ratio transfers from its definite cross size | 14 fixtures | not reported |
| [0007](patches/0007-block-scroll-overflow-last-margin.patch) block-scroll-overflow-last-margin | A block scroll container's scrollable overflow reaches its last in-flow child's bottom margin, then its bottom padding | `conformance/css`: `scroll/block-flow`, `scroll/block-last-margin` | not reported |
| [0008](patches/0008-aspect-ratio-limits-ratio-axis-only.patch) aspect-ratio-limits-ratio-axis-only | With `aspect-ratio`, only the ratio-determining axis's `min-*` / `max-*` transfer into the other axis; a leaf's given height is not floored by the ratio after `max-height` | `conformance/css`: `aspect-ratio/*`; 8 fixtures | #1418, items 1–2; the case of #1346's second commit |
| [0009](patches/0009-flex-basis-cross-size-keyword.patch) flex-basis-cross-size-keyword | A flex item whose cross size is a sizing keyword is measured for its flex base size under that keyword's constraint, not stretched to the line | `conformance/css`: `sizing/width-keywords-in-flex-column`; 1 fixture | not reported |
| [0010](patches/0010-leaf-measure-content-box.patch) leaf-measure-content-box | A leaf's measure function gets the leaf's size as its content box, without padding, border and scrollbar gutter | `conformance/css`: `sizing/padded-text-wraps-in-content-box`; 1 fixture | not reported |
| [0011](patches/0011-calc-indefinite-basis.patch) calc-indefinite-basis | A `calc()` that does not read its percentage basis resolves when the basis is indefinite | `conformance/css`: `sizing/calc-size-in-auto-height-parent`, `interpolate-size/height-to-auto-in-auto-parent` | not reported |
| [0012](patches/0012-calc-size-content-based.patch) calc-size-content-based | A `calc-size()` of `auto` or a content keyword is not a definite size, as `auto` is not. The tree says which values these are: `LayoutPartialTree::calc_is_content_based` | `conformance/css`: `sizing/calc-size-flex-item-automatic-minimum`, `sizing/calc-size-auto-is-no-percentage-basis` | not reported |

A fixture is an HTML file whose expected layout Chrome measures (Taffy's `gentest`). `conformance/css` is nucss's
[Chrome harness](../../conformance/css/README.md).

Known and not patched:

- With `box-sizing: content-box` and padding, Chrome applies the ratio to the content box and Taffy 0.16 does not
  (upstream #1347). A `flex-grow: 1; aspect-ratio: 4; padding-top: 40px` item in a 100px row is 65 high in Chrome and
  40 in Taffy.
- Size keywords in `min-*` / `max-*` (upstream #1215, #1237).

## The fork on GitHub

The patches' branches, with their Chrome fixtures and Taffy's tests, are at <https://github.com/sakhnyuk/taffy>.

| Branch | What |
|---|---|
| `fix/<patch name>` | one per patch. 0001–0006 are each based on upstream's `v0.16.1`; 0007 is based on the six merged, and each of 0008–0012 on the patch before it |
| `nucss/v0.16.1-patched` | all twelve combined. Its `src/` equals this folder's `src/` byte for byte |

An upstream pull request goes from a `fix/*` branch.

Taffy's own suite on the combined branch (`cargo test --no-fail-fast`): 7,504 tests pass and one fails,
`hand_written::scrollable_overflow::block_end_margins_do_not_extend_scrollable_overflow`. It holds upstream's
expectation, which patch 0007 departs from on Chrome's evidence. The branch of 0007 changes the test to Chrome's
numbers; the combined branch does not carry that commit.

## The clone

`vendor/taffy/check-clone.sh [path to a clone of the fork]` checks that three things agree, and exits non-zero on a
difference. Without a path it makes a temporary clone of the published fork.

1. The published 0.16.1 with `patches/*.patch` applied in order is this folder's `src/`.
2. The combined branch's `src/` is this folder's `src/`.
3. Each patch is the `src/` change that its branch brings in the fork.

Only the diff part of a patch file is compared, from its first `diff --git` line; the text above it is a
description. Three places where a patch and its branch differ by design:

- **0005 and 0006** were adapted to the patches before them when they were merged into the combined branch (a
  conflict in `flexbox.rs`). The patch is the merged version, not the branch's own diff against upstream.
- **0008** is based on the first commit of 0007's branch. A later commit there reflowed one expression in `block.rs`
  with `rustfmt`, and the patch keeps the first form. The combined branch has one whitespace-only commit for this.
- **0012**: its `block.rs` hunks sit one line higher on the combined branch, below that commit. The changed lines are
  the same.

The copy of the published crate can also be checked by hand:

```sh
diff -r ~/.cargo/registry/src/index.crates.io-*/taffy-0.16.1 vendor/taffy
```

It shows only `.cargo-ok` (cargo's own marker), the files added here and the files the patches change.

## Adding a patch

1. In a clone of the fork, make a `fix/<name>` branch with the change and its fixtures.
2. Cherry-pick it onto `nucss/v0.16.1-patched`.
3. Save its diff of `src/` as `patches/NNNN-<name>.patch` and apply it to this folder's `src/`.
4. Run `vendor/taffy/check-clone.sh <the clone>`.
5. Add a row to the table above.

## Dropping the fork

When upstream has released every patch, go back to the registry: in the root `Cargo.toml` write
`taffy = { version = "0.16.x", … }` without `path`, delete this folder and its `exclude` entry, and run the
workspace's tests and the conformance harnesses.

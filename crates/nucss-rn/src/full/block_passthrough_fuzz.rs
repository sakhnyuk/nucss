//! Deterministic differential fuzzer validating `YogaBlock` (`display: block` / `flow-root`
//! mapped to Yoga column + direct-child flex-item suppression) against Taffy's exact
//! `compute_block_layout` across 3,600 randomly generated CSS trees.

use crate::engine::NucRnEngine;
use crate::node::ComponentKind;
use crate::patch::{NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK, NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH};

struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    fn range(&mut self, n: usize) -> usize {
        (self.next_u64() as usize) % n
    }

    fn chance(&mut self, num: usize, den: usize) -> bool {
        self.range(den) < num
    }
}

struct FuzzNode {
    tag: i32,
    kind: ComponentKind,
    css: String,
    children: Vec<usize>,
    /// Intrinsic text-like measure parameters for foreign `<Text>` leaves.
    text_width: f32,
    text_line_height: f32,
}

struct FuzzTaffyTree {
    styles: Vec<taffy::Style>,
    children: Vec<Vec<taffy::NodeId>>,
    layouts: Vec<taffy::Layout>,
    is_leaf_text: Vec<Option<(f32, f32)>>,
    measure_only_depth: usize,
}

impl taffy::TraversePartialTree for FuzzTaffyTree {
    type ChildIter<'a> = std::iter::Copied<std::slice::Iter<'a, taffy::NodeId>>;

    fn child_ids(&self, parent_node_id: taffy::NodeId) -> Self::ChildIter<'_> {
        self.children[usize::from(parent_node_id)].iter().copied()
    }

    fn child_count(&self, parent_node_id: taffy::NodeId) -> usize {
        self.children[usize::from(parent_node_id)].len()
    }

    fn get_child_id(&self, parent_node_id: taffy::NodeId, child_index: usize) -> taffy::NodeId {
        self.children[usize::from(parent_node_id)][child_index]
    }
}

impl taffy::TraverseTree for FuzzTaffyTree {}

impl taffy::LayoutPartialTree for FuzzTaffyTree {
    type CoreContainerStyle<'a> = &'a taffy::Style;
    type CustomIdent = String;

    fn get_core_container_style(&self, node_id: taffy::NodeId) -> Self::CoreContainerStyle<'_> {
        &self.styles[usize::from(node_id)]
    }

    fn set_unrounded_layout(&mut self, node_id: taffy::NodeId, layout: &taffy::Layout) {
        if self.measure_only_depth == 0 {
            self.layouts[usize::from(node_id)] = *layout;
        }
    }

    fn compute_child_layout(
        &mut self,
        node_id: taffy::NodeId,
        inputs: taffy::LayoutInput,
    ) -> taffy::LayoutOutput {
        let idx = usize::from(node_id);
        if inputs.run_mode == taffy::RunMode::PerformHiddenLayout
            || self.styles[idx].display == taffy::Display::None
        {
            return taffy::compute_hidden_layout(self, node_id);
        }
        if let Some((intr_w, line_h)) = self.is_leaf_text[idx] {
            let style = self.styles[idx].clone();
            return taffy::compute_leaf_layout(
                inputs,
                &style,
                |_, _| 0.0,
                |known, avail| {
                    let avail_w = known.width.or(avail.width.into_option());
                    let w = match avail_w {
                        Some(aw) => intr_w.min(aw.max(1.0)),
                        None => intr_w,
                    };
                    let lines = if w < intr_w && w > 1.0 {
                        (intr_w / w).ceil().min(6.0)
                    } else {
                        1.0
                    };
                    let h = known.height.unwrap_or(lines * line_h);
                    taffy::Size { width: w, height: h }
                },
            );
        }
        match self.styles[idx].display {
            taffy::Display::Block | taffy::Display::FlowRoot => {
                // Mirror `CssViewShadowNode::measureContent` (`NUC_RN_LAYOUT_FLAG_MEASURE_ONLY`),
                // which runs `compute_root_layout` (`PerformLayout` without committing frames)
                // so Taffy island roots measure escaping child margins accurately instead of
                // hitting `ComputeSize`'s fixed-height short-circuit.
                if inputs.run_mode == taffy::RunMode::ComputeSize {
                    let mut measure_in = inputs;
                    measure_in.run_mode = taffy::RunMode::PerformLayout;
                    self.measure_only_depth += 1;
                    let out = taffy::compute_block_layout(self, node_id, measure_in, None);
                    self.measure_only_depth -= 1;
                    return out;
                }
                taffy::compute_block_layout(self, node_id, inputs, None)
            }
            taffy::Display::Flex => taffy::compute_flexbox_layout(self, node_id, inputs),
            taffy::Display::None => taffy::compute_hidden_layout(self, node_id),
            _ => taffy::compute_block_layout(self, node_id, inputs, None),
        }
    }
}

impl taffy::CacheTree for FuzzTaffyTree {
    fn cache_get(
        &self,
        _node_id: taffy::NodeId,
        _input: &taffy::LayoutInput,
    ) -> Option<taffy::LayoutOutput> {
        None
    }

    fn cache_store(
        &mut self,
        _node_id: taffy::NodeId,
        _input: &taffy::LayoutInput,
        _output: taffy::LayoutOutput,
    ) {
    }

    fn cache_clear(&mut self, _node_id: taffy::NodeId) {}
}

impl taffy::LayoutContainingBlock for FuzzTaffyTree {
    type OofItemStyle<'a> = &'a taffy::Style;

    fn get_oof_item_style(&self, node_id: taffy::NodeId) -> Self::OofItemStyle<'_> {
        &self.styles[usize::from(node_id)]
    }

    fn clear_hoisted_children(&mut self, _node_id: taffy::NodeId) {}
    fn add_hoisted_children(&mut self, _node_id: taffy::NodeId, _hoisted: &[taffy::NodeId]) {}
}

impl taffy::LayoutBlockContainer for FuzzTaffyTree {
    type BlockContainerStyle<'a> = &'a taffy::Style;
    type BlockItemStyle<'a> = &'a taffy::Style;

    fn get_block_container_style(&self, node_id: taffy::NodeId) -> Self::BlockContainerStyle<'_> {
        &self.styles[usize::from(node_id)]
    }

    fn get_block_child_style(&self, child_node_id: taffy::NodeId) -> Self::BlockItemStyle<'_> {
        &self.styles[usize::from(child_node_id)]
    }
}

impl taffy::LayoutFlexboxContainer for FuzzTaffyTree {
    type FlexboxContainerStyle<'a> = &'a taffy::Style;
    type FlexboxItemStyle<'a> = &'a taffy::Style;

    fn get_flexbox_container_style(
        &self,
        node_id: taffy::NodeId,
    ) -> Self::FlexboxContainerStyle<'_> {
        &self.styles[usize::from(node_id)]
    }

    fn get_flexbox_child_style(&self, child_node_id: taffy::NodeId) -> Self::FlexboxItemStyle<'_> {
        &self.styles[usize::from(child_node_id)]
    }
}

fn build_random_style(rng: &mut Rng, is_leaf: bool, depth: usize, clean_bias: bool) -> String {
    let mut decls = Vec::new();
    if is_leaf {
        // Leaf: occasionally give display: none, margins, width/height, flex item props.
        if !clean_bias && rng.chance(1, 10) {
            decls.push("display: none;".to_string());
        }
    } else {
        let disp = if depth == 0 {
            if rng.chance(2, 3) {
                "display: block;"
            } else {
                "display: flow-root;"
            }
        } else if clean_bias {
            match rng.range(5) {
                0..=2 => "display: block;",
                3 => "display: flow-root;",
                _ => "display: flex;",
            }
        } else {
            match rng.range(7) {
                0..=2 => "display: block;",
                3 => "display: flow-root;",
                4 => "display: flex;",
                5 => "display: inline-block;",
                _ => "display: none;",
            }
        };
        decls.push(disp.to_string());
    }

    // Width / Height / Min / Max
    if rng.chance(1, 3) {
        match rng.range(4) {
            0 => decls.push(format!("width: {}px;", 40 + rng.range(220))),
            1 => decls.push(format!("width: {}%;", 20 + rng.range(85))),
            2 => decls.push("width: auto;".to_string()),
            _ => decls.push(format!("width: {}px;", 320 + rng.range(80))), // intentional overflow
        }
    }
    if rng.chance(1, 3) {
        match rng.range(3) {
            0 => decls.push(format!("height: {}px;", 16 + rng.range(90))),
            1 => decls.push(format!("height: {}%;", 20 + rng.range(60))),
            _ => decls.push("height: auto;".to_string()),
        }
    }
    if rng.chance(1, 5) {
        decls.push(format!("min-width: {}px;", 20 + rng.range(120)));
    }
    if rng.chance(1, 5) {
        decls.push(format!("max-width: {}px;", 60 + rng.range(200)));
    }
    if rng.chance(1, 5) {
        decls.push(format!("min-height: {}px;", 10 + rng.range(60)));
    }
    if rng.chance(1, 6) {
        decls.push(format!("max-height: {}px;", 40 + rng.range(120)));
    }

    // Padding & border (only BorderBox when clean_bias; mix ContentBox otherwise).
    // Note: horizontal `%` padding is tested here and vertical `%` padding/margin is additionally
    // verified against real `facebook::yoga` (Taffy flexbox resolves vertical `%` against height
    // when indefinite, whereas both CSS block and real Yoga resolve against width).
    if !clean_bias && rng.chance(1, 10) {
        decls.push("box-sizing: content-box;".to_string());
    }
    if rng.chance(2, 5) {
        let p = [0, 4, 8, 12, 16][rng.range(5)];
        if rng.chance(1, 4) {
            let pct = 2 + rng.range(10);
            decls.push(format!("padding-left: {pct}%; padding-right: {pct}%; padding-top: {p}px; padding-bottom: {p}px;"));
        } else {
            decls.push(format!("padding: {p}px;"));
        }
    }
    if rng.chance(1, 4) {
        let b = [1, 2, 4][rng.range(3)];
        decls.push(format!("border: {b}px solid #222;"));
    }

    // Margins (with clean_bias mostly non-collapsing: either mb OR mt, positive; otherwise adversarial)
    if clean_bias {
        match rng.range(6) {
            0 => decls.push(format!("margin-bottom: {}px;", 4 + rng.range(20))),
            1 => decls.push(format!("margin-left: {}px; margin-right: {}px;", rng.range(24), rng.range(24))),
            2 => decls.push(format!("margin-left: {}%; margin-right: {}%;", 2 + rng.range(8), 2 + rng.range(8))),
            _ => {}
        }
    } else {
        match rng.range(7) {
            0 => decls.push(format!("margin-top: {}px;", 4 + rng.range(20))),
            1 => decls.push(format!("margin-bottom: {}px;", 4 + rng.range(20))),
            2 => decls.push(format!("margin-top: {}px; margin-bottom: {}px;", 4 + rng.range(16), 4 + rng.range(16))),
            3 => decls.push("margin-top: -8px;".to_string()),
            4 => decls.push("margin-left: auto; margin-right: auto;".to_string()),
            5 => decls.push("margin-top: auto;".to_string()),
            _ => {}
        }
    }

    // Flex container & flex-item properties (must be ignored/suppressed on YogaBlock!)
    if rng.chance(1, 3) {
        let fd = ["row", "column", "row-reverse"][rng.range(3)];
        decls.push(format!("flex-direction: {fd};"));
    }
    if rng.chance(1, 4) {
        let gap = [4, 8, 12][rng.range(3)];
        decls.push(format!("gap: {gap}px;"));
    }
    if rng.chance(1, 3) {
        let fg = [0, 1, 2][rng.range(3)];
        let fs = [0, 1, 2][rng.range(3)];
        decls.push(format!("flex-grow: {fg}; flex-shrink: {fs};"));
    }
    if rng.chance(1, 4) {
        let fb = ["auto", "0px", "40px", "25%"][rng.range(4)];
        decls.push(format!("flex-basis: {fb};"));
    }
    if rng.chance(1, 4) {
        let aself = ["auto", "center", "flex-end", "flex-start"][rng.range(4)];
        decls.push(format!("align-self: {aself};"));
    }
    if rng.chance(1, 6) {
        let ov = ["visible", "hidden"][rng.range(2)];
        decls.push(format!("overflow: {ov};"));
    }
    if rng.chance(1, 5) {
        if clean_bias {
            match rng.range(6) {
                0..=2 => decls.push("position: relative; top: 3px; left: 5px;".to_string()),
                3 => decls.push("position: relative; top: 50%;".to_string()),
                4 => decls.push("position: relative; left: 20%;".to_string()),
                _ => decls.push("position: relative; bottom: 25%;".to_string()),
            }
        } else {
            match rng.range(5) {
                0 => decls.push("position: relative; top: 3px; left: 5px;".to_string()),
                1 => decls.push("position: relative; top: 50%;".to_string()),
                2 => decls.push("position: relative; bottom: 25%;".to_string()),
                3 => decls.push("position: relative; left: 20%;".to_string()),
                _ => decls.push("position: relative; right: 15%; top: 10%;".to_string()),
            }
        }
    } else if !clean_bias && rng.chance(1, 10) {
        decls.push("position: absolute; top: 4px; left: 6px;".to_string());
    }
    if rng.chance(1, 8) {
        decls.push("direction: rtl;".to_string());
    }
    if !clean_bias && rng.chance(1, 12) {
        decls.push("align-content: center;".to_string());
    }

    decls.join(" ")
}

fn generate_tree(rng: &mut Rng, clean_bias: bool) -> Vec<FuzzNode> {
    let mut nodes = Vec::new();
    fn add_node(
        rng: &mut Rng,
        nodes: &mut Vec<FuzzNode>,
        depth: usize,
        clean_bias: bool,
    ) -> usize {
        let idx = nodes.len();
        let tag = 10 + idx as i32;
        let is_leaf = depth >= 3 || (depth >= 1 && rng.chance(2, 5));
        let kind = if is_leaf && rng.chance(1, 2) {
            ComponentKind::Text
        } else {
            ComponentKind::CssView
        };
        let css = build_random_style(rng, is_leaf, depth, clean_bias);
        nodes.push(FuzzNode {
            tag,
            kind,
            css,
            children: Vec::new(),
            text_width: (40 + rng.range(180)) as f32,
            text_line_height: (16 + rng.range(12)) as f32,
        });
        if !is_leaf {
            let n_kids = if depth == 0 {
                1 + rng.range(5)
            } else {
                rng.range(4)
            };
            let mut kids = Vec::with_capacity(n_kids);
            for _ in 0..n_kids {
                if nodes.len() >= 14 {
                    break;
                }
                kids.push(add_node(rng, nodes, depth + 1, clean_bias));
            }
            nodes[idx].children = kids;
        }
        idx
    }
    add_node(rng, &mut nodes, 0, clean_bias);
    nodes
}

fn compile_full_sheet(css: &str) -> Vec<u8> {
    let out = css_compiler::compile_for(&[("fuzz.css", css)], css_compiler::TargetProfile::RnFull)
        .expect("compile fuzz css");
    postcard::to_allocvec(&out.sheet).expect("encode fuzz sheet")
}

fn to_taffy_style(ls: &taffy::LayoutStyle) -> taffy::Style {
    // Convert `taffy::LayoutStyle` into concrete `taffy::Style` for direct tree layout comparison.
    taffy::Style {
        display: ls.display(),
        box_sizing: taffy::CoreStyle::box_sizing(ls),
        overflow: taffy::CoreStyle::overflow(ls),
        position: taffy::CoreStyle::position(ls),
        inset: taffy::CoreStyle::inset(ls),
        size: taffy::CoreStyle::size(ls),
        min_size: taffy::CoreStyle::min_size(ls),
        max_size: taffy::CoreStyle::max_size(ls),
        aspect_ratio: taffy::CoreStyle::aspect_ratio(ls),
        margin: taffy::CoreStyle::margin(ls),
        padding: taffy::CoreStyle::padding(ls),
        border: taffy::CoreStyle::border(ls),
        align_items: taffy::FlexboxContainerStyle::align_items(ls),
        align_self: taffy::FlexboxItemStyle::align_self(ls),
        justify_items: taffy::BlockContainerStyle::justify_items(ls),
        justify_self: taffy::BlockItemStyle::justify_self(ls),
        align_content: taffy::BlockContainerStyle::align_content(ls),
        justify_content: taffy::FlexboxContainerStyle::justify_content(ls),
        gap: taffy::FlexboxContainerStyle::gap(ls),
        flex_direction: taffy::FlexboxContainerStyle::flex_direction(ls),
        flex_wrap: taffy::FlexboxContainerStyle::flex_wrap(ls),
        flex_basis: taffy::FlexboxItemStyle::flex_basis(ls),
        flex_grow: taffy::FlexboxItemStyle::flex_grow(ls),
        flex_shrink: taffy::FlexboxItemStyle::flex_shrink(ls),
        text_align: taffy::BlockContainerStyle::text_align(ls),
        item_is_table: taffy::BlockItemStyle::is_table(ls),
        direction: taffy::CoreStyle::direction(ls),
        ..taffy::Style::DEFAULT
    }
}

#[test]
fn yoga_block_diff_fuzz_400_trees_against_taffy_block_layout() {
    let mut rng = Rng(0x5EED_B10C_CAFE_14A0);
    let mut total_trees = 0usize;
    let mut trees_with_yoga_block = 0usize;
    let mut yoga_block_containers_checked = 0usize;
    let mut rejected_containers_seen = 0usize;

    // 3,600 deterministic trees: 3,000 clean-biased (yielding 350+ trees with YogaBlock containers)
    // + 600 adversarial (heavy margin collapsing, negative/auto margins, inline-block, absolute,
    // content-box, align-content, % heights/widths and % relative insets).
    for tree_idx in 0..3600 {
        let clean_bias = tree_idx < 3000;
        let nodes = generate_tree(&mut rng, clean_bias);
        total_trees += 1;

        let mut css = String::from("* { box-sizing: border-box; }\n");
        for (i, n) in nodes.iter().enumerate() {
            css.push_str(&format!(".n{i} {{ {} }}\n", n.css));
        }

        let mut engine = NucRnEngine::new();
        let bin = compile_full_sheet(&css);
        engine.set_stylesheet(&bin).unwrap();

        // Outer RN flex host (tag 1) wrapping the generated root (tag 10).
        engine.upsert_node(1, 1, 0, ComponentKind::View as u32, "", &[], &[]);
        for (i, n) in nodes.iter().enumerate() {
            let parent_tag = if i == 0 {
                1
            } else {
                nodes
                    .iter()
                    .find(|p| p.children.contains(&i))
                    .map_or(1, |p| p.tag)
            };
            let cls = format!("n{i}");
            engine.upsert_node(1, n.tag, parent_tag, n.kind as u32, &cls, &[], &[]);
        }
        engine.set_children(1, 1, &[nodes[0].tag]);
        for n in &nodes {
            if !n.children.is_empty() {
                let ctags: Vec<i32> = n.children.iter().map(|&ci| nodes[ci].tag).collect();
                engine.set_children(1, n.tag, &ctags);
            }
        }
        engine.commit(1, |_| {});

        // Collect which containers passed the `YogaBlock` guard vs stayed on Taffy.
        let mut is_yoga_block = vec![false; nodes.len()];
        let mut any_yoga_block = false;
        for (i, n) in nodes.iter().enumerate() {
            if n.kind == ComponentKind::CssView
                && let Some(meta) = engine.get_css_view_meta(1, n.tag)
            {
                let mask = NUC_RN_CSS_VIEW_FLAG_YOGA_PASSTHROUGH | NUC_RN_CSS_VIEW_FLAG_YOGA_BLOCK;
                if (meta.flags & mask) == mask {
                    is_yoga_block[i] = true;
                    any_yoga_block = true;
                    yoga_block_containers_checked += 1;
                } else {
                    rejected_containers_seen += 1;
                }
            }
        }
        if !any_yoga_block {
            continue;
        }
        trees_with_yoga_block += 1;

        // Extract resolved Taffy styles from the engine (skipping trees where a nested non-block
        // node didn't need FullNodeData — compute via `css_layout` fallback if `full` is None).
        let mut ref_styles = Vec::with_capacity(nodes.len());
        let mut leaf_text = Vec::with_capacity(nodes.len());
        let mut skip_tree = false;
        for n in &nodes {
            let nidx = engine.tree.get_idx(1, n.tag).unwrap();
            let Some(full) = engine.tree.node(nidx).full.as_deref() else {
                // Non-CssView child of a `display: flex` YogaPassthrough node legitimately skips
                // FullNodeData; construct its default leaf style.
                if n.kind == ComponentKind::Text {
                    ref_styles.push(taffy::Style {
                        box_sizing: taffy::BoxSizing::BorderBox,
                        ..taffy::Style::DEFAULT
                    });
                    leaf_text.push(Some((n.text_width, n.text_line_height)));
                    continue;
                }
                skip_tree = true;
                break;
            };
            ref_styles.push(to_taffy_style(&full.layout_style));
            if n.kind == ComponentKind::Text {
                leaf_text.push(Some((n.text_width, n.text_line_height)));
            } else {
                leaf_text.push(None);
            }
        }
        if skip_tree {
            continue;
        }

        // Build YogaBlock-simulated styles:
        // Every `is_yoga_block[i]` container becomes Yoga column flex + zero gap, and every direct
        // child of a `YogaBlock` container gets flexGrow=0, flexShrink=0, flexBasis=auto, alignSelf=auto.
        // Note: Yoga has no CSS Flexbox §4.5 automatic min-size (`min-width: auto` == 0 in Yoga),
        // so on `YogaBlock`-modeled flex items whose `min_size` is auto, set `min_size` to `0px`
        // to match real Yoga behavior.
        let mut yoga_styles = ref_styles.clone();
        for (i, n) in nodes.iter().enumerate() {
            if !is_yoga_block[i] {
                continue;
            }
            let ps = &mut yoga_styles[i];
            ps.display = taffy::Display::Flex;
            ps.flex_direction = taffy::FlexDirection::Column;
            ps.flex_wrap = taffy::FlexWrap::NoWrap;
            ps.justify_content = taffy::AlignContent::FLEX_START;
            ps.align_items = taffy::AlignItems::STRETCH;
            ps.align_content = taffy::AlignContent::FLEX_START;
            ps.gap = taffy::Size::zero();
            for &ci in &n.children {
                let cs = &mut yoga_styles[ci];
                cs.flex_grow = 0.0;
                cs.flex_shrink = 0.0;
                cs.flex_basis = taffy::Dimension::auto();
                cs.align_self = None;
                if cs.min_size.width.is_auto() {
                    cs.min_size.width = taffy::LengthPercentageAuto::length(0.0);
                }
                if cs.min_size.height.is_auto() {
                    cs.min_size.height = taffy::LengthPercentageAuto::length(0.0);
                }
            }
        }

        // Wrap root node 0 in a synthetic RN `RootView` (index `root_idx = nodes.len()`),
        // matching RN Fabric's outer `flex-direction: column; align-items: stretch` viewport container.
        let root_idx = nodes.len();
        let scenarios: [(taffy::FlexDirection, Option<f32>, taffy::AvailableSpace); 3] = [
            (taffy::FlexDirection::Column, None, taffy::AvailableSpace::MaxContent),
            (taffy::FlexDirection::Column, Some(240.0), taffy::AvailableSpace::Definite(240.0)),
            (taffy::FlexDirection::Row, None, taffy::AvailableSpace::MaxContent),
        ];

        let mut children_map: Vec<Vec<taffy::NodeId>> = nodes
            .iter()
            .map(|n| n.children.iter().copied().map(taffy::NodeId::from).collect())
            .collect();
        children_map.push(vec![taffy::NodeId::from(0usize)]);
        let mut leaf_text_with_root = leaf_text.clone();
        leaf_text_with_root.push(None);

        for (root_dir, root_h, avail_h) in scenarios {
            let root_style = taffy::Style {
                display: taffy::Display::Flex,
                flex_direction: root_dir,
                align_items: taffy::AlignItems::STRETCH,
                size: taffy::Size {
                    width: taffy::Dimension::length(360.0),
                    height: root_h.map_or_else(taffy::Dimension::auto, taffy::Dimension::length),
                },
                ..taffy::Style::DEFAULT
            };
            let mut ref_with_root = ref_styles.clone();
            ref_with_root.push(root_style.clone());
            let mut yoga_with_root = yoga_styles.clone();
            yoga_with_root.push(root_style);

            let mut ref_tree = FuzzTaffyTree {
                styles: ref_with_root,
                children: children_map.clone(),
                layouts: vec![taffy::Layout::new(); nodes.len() + 1],
                is_leaf_text: leaf_text_with_root.clone(),
                measure_only_depth: 0,
            };
            let mut yoga_tree = FuzzTaffyTree {
                styles: yoga_with_root,
                children: children_map.clone(),
                layouts: vec![taffy::Layout::new(); nodes.len() + 1],
                is_leaf_text: leaf_text_with_root.clone(),
                measure_only_depth: 0,
            };

            let avail = taffy::Size {
                width: taffy::AvailableSpace::Definite(360.0),
                height: avail_h,
            };
            taffy::compute_root_layout(&mut ref_tree, taffy::NodeId::from(root_idx), avail);
            taffy::compute_root_layout(&mut yoga_tree, taffy::NodeId::from(root_idx), avail);

            for i in 0..nodes.len() {
                let rl = ref_tree.layouts[i];
                let yl = yoga_tree.layouts[i];
                let dx = (rl.location.x - yl.location.x).abs();
                let dy = (rl.location.y - yl.location.y).abs();
                let dw = (rl.size.width - yl.size.width).abs();
                let dh = (rl.size.height - yl.size.height).abs();
                assert!(
                    dx <= 0.01 && dy <= 0.01 && dw <= 0.01 && dh <= 0.01,
                    "Tree #{tree_idx} node {i} (yoga_block={:?}, children={:?}) diverged under {avail:?}:\n  ref = {:?}\n  yoga= {:?}\nCSS:\n{css}",
                    is_yoga_block,
                    children_map,
                    rl,
                    yl,
                );
            }
        }
    }

    eprintln!(
        "[YogaBlock diff-fuzz] total_trees={total_trees} trees_with_yoga_block={trees_with_yoga_block} yoga_block_containers={yoga_block_containers_checked} rejected_containers={rejected_containers_seen}"
    );
    assert!(
        trees_with_yoga_block >= 300,
        "expected >= 300 trees with YogaBlock containers, got {trees_with_yoga_block} / {total_trees}"
    );
    assert!(
        yoga_block_containers_checked >= 350,
        "expected >= 350 YogaBlock containers checked, got {yoga_block_containers_checked}"
    );
    assert!(
        rejected_containers_seen > 0,
        "fuzzer must also exercise rejected Taffy containers"
    );
}

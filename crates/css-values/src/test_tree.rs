//! A minimal Taffy tree for the tests: block, flex and grid containers, empty leaves, and
//! `calc()` resolved from one [`Calcs`] — the shape the engine's own tree has to take.

use taffy::{
    AvailableSpace, Cache, CacheTree, CalcHandle, Display, Layout, LayoutInput, LayoutOutput,
    LayoutStyle, NodeId, RunMode, Size, compute_block_layout, compute_cached_layout,
    compute_flexbox_layout, compute_grid_layout, compute_hidden_layout, compute_leaf_layout,
    compute_oof_layout, compute_root_layout,
};

use crate::calc::Calcs;

struct Node {
    style: LayoutStyle,
    cache: Cache,
    layout: Layout,
    children: Vec<usize>,
    hoisted: Vec<NodeId>,
    /// What [`Calcs::take_pending`] gave this node with its style.
    owned: Vec<u32>,
}

#[derive(Default)]
pub(crate) struct Tree {
    nodes: Vec<Node>,
    pub(crate) calcs: Calcs,
}

impl Tree {
    /// A node with `style`; it owns the handles made since the last node.
    pub(crate) fn add(&mut self, style: LayoutStyle, children: &[usize]) -> usize {
        let owned = self.calcs.take_pending();
        self.nodes.push(Node {
            style,
            cache: Cache::new(),
            layout: Layout::new(),
            children: children.to_vec(),
            hoisted: Vec::new(),
            owned,
        });
        self.nodes.len() - 1
    }

    /// Gives a node another style; its old handles are released.
    pub(crate) fn set_style(&mut self, node: usize, style: LayoutStyle) {
        let owned = self.calcs.take_pending();
        let n = &mut self.nodes[node];
        n.style = style;
        let old = std::mem::replace(&mut n.owned, owned);
        self.calcs.release(old);
        for n in &mut self.nodes {
            n.cache.clear();
        }
    }

    pub(crate) fn compute(&mut self, root: usize, width: f32, height: f32) {
        compute_root_layout(
            self,
            NodeId::from(root),
            Size {
                width: AvailableSpace::Definite(width),
                height: AvailableSpace::Definite(height),
            },
        );
    }

    /// `(x, y, width, height)` of the last layout, relative to the parent.
    pub(crate) fn frame(&self, node: usize) -> (f32, f32, f32, f32) {
        let l = &self.nodes[node].layout;
        (l.location.x, l.location.y, l.size.width, l.size.height)
    }

    fn node(&self, id: NodeId) -> &Node {
        &self.nodes[usize::from(id)]
    }

    fn node_mut(&mut self, id: NodeId) -> &mut Node {
        &mut self.nodes[usize::from(id)]
    }
}

pub(crate) struct ChildIter<'a>(std::slice::Iter<'a, usize>);

impl Iterator for ChildIter<'_> {
    type Item = NodeId;
    fn next(&mut self) -> Option<NodeId> {
        self.0.next().copied().map(NodeId::from)
    }
}

impl taffy::TraversePartialTree for Tree {
    type ChildIter<'a> = ChildIter<'a>;

    fn child_ids(&self, node: NodeId) -> ChildIter<'_> {
        ChildIter(self.node(node).children.iter())
    }

    fn child_count(&self, node: NodeId) -> usize {
        self.node(node).children.len()
    }

    fn get_child_id(&self, node: NodeId, index: usize) -> NodeId {
        NodeId::from(self.node(node).children[index])
    }
}

impl taffy::TraverseTree for Tree {}

impl taffy::LayoutPartialTree for Tree {
    type CustomIdent = String;
    type CoreContainerStyle<'a> = &'a LayoutStyle;

    fn get_core_container_style(&self, node: NodeId) -> &LayoutStyle {
        &self.node(node).style
    }

    fn resolve_calc_value(&self, val: CalcHandle, basis: f32) -> f32 {
        self.calcs.resolve(val, basis)
    }

    fn set_unrounded_layout(&mut self, node: NodeId, layout: &Layout) {
        self.node_mut(node).layout = *layout;
    }

    fn compute_child_layout(&mut self, node: NodeId, inputs: LayoutInput) -> LayoutOutput {
        if inputs.run_mode == RunMode::PerformHiddenLayout {
            return compute_hidden_layout(self, node);
        }
        compute_cached_layout(self, node, inputs, |tree, node, inputs| {
            let n = tree.node(node);
            let mut out = match (n.style.display(), n.children.is_empty()) {
                (Display::None, _) => compute_hidden_layout(tree, node),
                (Display::Block, false) => compute_block_layout(tree, node, inputs, None),
                (Display::FlowRoot, false) => compute_block_layout(tree, node, inputs, None),
                (Display::Flex, false) => compute_flexbox_layout(tree, node, inputs),
                (Display::Grid, false) => compute_grid_layout(tree, node, inputs),
                (_, true) => {
                    let calcs = &tree.calcs;
                    compute_leaf_layout(
                        inputs,
                        &n.style,
                        |h, b| calcs.resolve(h, b),
                        |_, _| Size::ZERO,
                    )
                }
            };
            if inputs.run_mode == RunMode::PerformLayout {
                compute_oof_layout(tree, node, &mut out);
            }
            out
        })
    }
}

impl taffy::LayoutContainingBlock for Tree {
    type OofItemStyle<'a> = &'a LayoutStyle;

    fn get_oof_item_style(&self, node: NodeId) -> &LayoutStyle {
        &self.node(node).style
    }

    fn clear_hoisted_children(&mut self, node: NodeId) {
        self.node_mut(node).hoisted.clear();
    }

    fn add_hoisted_children(&mut self, node: NodeId, hoisted: &[NodeId]) {
        self.node_mut(node).hoisted.extend_from_slice(hoisted);
    }
}

impl CacheTree for Tree {
    fn cache_get(&self, node: NodeId, input: &LayoutInput) -> Option<LayoutOutput> {
        self.node(node).cache.get(input)
    }

    fn cache_store(&mut self, node: NodeId, input: &LayoutInput, out: LayoutOutput) {
        self.node_mut(node).cache.store(input, out);
    }

    fn cache_clear(&mut self, node: NodeId) {
        self.node_mut(node).cache.clear();
    }
}

impl taffy::LayoutFlexboxContainer for Tree {
    type FlexboxContainerStyle<'a> = &'a LayoutStyle;
    type FlexboxItemStyle<'a> = &'a LayoutStyle;

    fn get_flexbox_container_style(&self, node: NodeId) -> &LayoutStyle {
        &self.node(node).style
    }

    fn get_flexbox_child_style(&self, node: NodeId) -> &LayoutStyle {
        &self.node(node).style
    }
}

impl taffy::LayoutGridContainer for Tree {
    type GridContainerStyle<'a> = &'a LayoutStyle;
    type GridItemStyle<'a> = &'a LayoutStyle;

    fn get_grid_container_style(&self, node: NodeId) -> &LayoutStyle {
        &self.node(node).style
    }

    fn get_grid_child_style(&self, node: NodeId) -> &LayoutStyle {
        &self.node(node).style
    }
}

impl taffy::LayoutBlockContainer for Tree {
    type BlockContainerStyle<'a> = &'a LayoutStyle;
    type BlockItemStyle<'a> = &'a LayoutStyle;

    fn get_block_container_style(&self, node: NodeId) -> &LayoutStyle {
        &self.node(node).style
    }

    fn get_block_child_style(&self, node: NodeId) -> &LayoutStyle {
        &self.node(node).style
    }
}

//! Which rules of a compiled stylesheet apply to a node of the host's tree.
//!
//! - [`Sheet`]: a stylesheet checked for use ([`checked`]) and indexed: rules by their subject's
//!   first class, by component, the rest; the complex rules again with an ancestor bloom filter
//!   ([`ComplexIndex`]), and what they read (siblings, children, states) for invalidation.
//! - [`MatchTree`]: what matching reads of the host's tree, the node's states included.
//! - [`Matcher`]: right-to-left matching of a selector against a node.
//! - [`Sheet::node_match`] / [`Sheet::applying`] / [`Sheet::match_node`]: the rules that can
//!   apply to a node ([`NodeMatch`], shared between nodes through a [`MatchCache`]), and those
//!   that apply now, in cascade order. The cascade itself (merging declarations, `!important`
//!   order) is not here.
//! - [`Env`], [`Sheet::condition_bits`]: `@media`; [`Sheet::container_holds`]: `@container`
//!   against facts of a container the caller finds.

mod hash;
mod invalidation;
mod matcher;
mod media;
mod node;
mod sheet;
mod tree;

pub use hash::{FxBuild, FxHashMap, FxHashSet, FxHasher};
pub use invalidation::{Entry, Invalidation, Reach, Req};
pub use matcher::Matcher;
pub use media::{
    ContainerFacts, Env, Insets, MAX_MEDIA_DEPTH, StyleQuery, container_query_holds, holds,
    query_reads_size, query_reads_style, query_reads_viewport,
};
pub use node::{KindSimpleSummary, MatchCache, MatchStats, NodeMatch, NodeMatchOutcome};
pub use sheet::{
    ComplexIndex, DiagKind, Diagnostic, MAX_NODE_RULES, Sheet, StateReads, checked, own_bloom,
    own_bloom_with,
};
pub use tree::{MatchTree, Place, Position, Siblings, scan_position};

#[cfg(test)]
mod tests;

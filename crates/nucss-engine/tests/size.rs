//! A node is created for every view, far more often than anything else is done to it: what it
//! weighs is paid at every creation and in the memory a tree holds (docs/internals/TAFFY-PERF.md).

#[test]
fn a_node_stays_compact() {
    let node_size = std::mem::size_of::<nucss_engine::Node>();
    let cache_size = std::mem::size_of::<taffy::Cache>();
    let style_size = std::mem::size_of::<taffy::LayoutStyle>();
    assert!(
        cache_size <= 128,
        "taffy::Cache is {cache_size} bytes (expected <= 128)"
    );
    assert!(
        style_size <= 160,
        "taffy::LayoutStyle is {style_size} bytes (expected <= 160)"
    );
    assert!(
        node_size <= 464,
        "Node is {node_size} bytes (expected <= 464)"
    );
}

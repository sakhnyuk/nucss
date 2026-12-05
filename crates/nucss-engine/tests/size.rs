//! A node is created for every view, far more often than anything else is done to it: what it
//! weighs is paid at every creation and in the memory a tree holds (docs/internals/TAFFY-PERF.md).

#[test]
fn a_node_weighs_at_most_about_a_kilobyte() {
    let size = std::mem::size_of::<nucss_engine::Node>();
    // 2,208 bytes before the `layout` prop's style and the place-dependent style went out of line;
    // the out-of-flow and `order` lists went out of line too when the attributes and reader bits of
    // CSS selectors' matching (+24 bytes in `CssNode`) came in.
    assert!(size <= 1_120, "Node is {size} bytes");
}

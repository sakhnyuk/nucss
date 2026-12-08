//! Integration tests for RTL: `dir` attribute, `:dir()` selector, invalidation, `ShareKey`,
//! 2-phase cascade, logical properties, layout direction, and paint wire output.

use std::cell::RefCell;
use std::ffi::{c_char, c_int, c_void};

use css_paint::StyleValue;
use css_schema::{Direction, StyleProp};
use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;

const VIEW: u16 = 1;
const TEXT: u16 = 2;
const SCROLL: u16 = 3;
const SCROLL_CONTENT: u16 = 6;
const FLAG_AUTO_RTL: u8 = 16;

type Batch = (usize, Vec<(StyleProp, StyleValue)>);

thread_local! {
    static PAINTED: RefCell<Vec<Batch>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "C" fn on_paint(owner: *mut c_void, bytes: *const u8, len: usize) {
    let records = css_paint::decode(unsafe { std::slice::from_raw_parts(bytes, len) }).unwrap();
    PAINTED.with(|p| p.borrow_mut().push((owner as usize, records)));
}

unsafe extern "C" fn on_frame(_: *mut c_void, _: f32, _: f32, _: f32, _: f32) {}
unsafe extern "C" fn on_noop(_: *mut c_void) {}

unsafe extern "C" fn measure_text(_: *mut c_void, _: f32, _: c_int, _: f32, _: c_int) -> NLSize {
    NLSize {
        width: 40.0,
        height: 16.0,
    }
}

fn take_paint() -> Vec<Batch> {
    PAINTED.with(|p| std::mem::take(&mut *p.borrow_mut()))
}

fn load(css: &str) {
    let compiled = css_compiler::compile(&[("rtl.css", css)])
        .unwrap_or_else(|e| panic!("compile failed: {e:?}"));
    assert!(compiled.warnings.is_empty(), "warnings: {:?}", compiled.warnings);
    let bytes = postcard::to_allocvec(&compiled.sheet).unwrap();
    let rc = unsafe { nuc_set_stylesheet(bytes.as_ptr(), bytes.len()) };
    assert_eq!(rc, 0);
}

unsafe fn set_class(n: *mut Node, cls: &str) {
    unsafe {
        nuc_node_set_class_name(n, cls.as_ptr().cast::<c_char>(), cls.len());
    }
}

unsafe fn set_attr(n: *mut Node, name: &str, value: Option<&str>) {
    unsafe {
        match value {
            Some(v) => nuc_node_set_attribute(
                n,
                name.as_ptr().cast::<c_char>(),
                name.len(),
                v.as_ptr().cast::<c_char>(),
                v.len(),
            ),
            None => nuc_node_set_attribute(
                n,
                name.as_ptr().cast::<c_char>(),
                name.len(),
                std::ptr::null(),
                0,
            ),
        }
    }
}

unsafe fn make_view(cls: &str) -> *mut Node {
    unsafe {
        let n = NLCreate(1.0);
        nuc_node_set_element(n, VIEW);
        if !cls.is_empty() {
            set_class(n, cls);
        }
        n
    }
}

unsafe fn solve(root: *mut Node, w: f32, h: f32) {
    unsafe {
        NLSolve(root, w, h);
        NLApplyLayout(root);
    }
}

#[test]
fn dir_attribute_drives_dir_pseudo_and_restyles_subtree() {
    load(
        "
        .root { width: 200px; height: 100px; }
        .item { width: 10px; height: 10px; }
        .item:dir(rtl) { width: 77px; }
        .item:dir(ltr) { height: 33px; }
        .a:dir(rtl) + .b { width: 55px; }
        .host:has(:dir(rtl)) { height: 88px; }
        ",
    );
    unsafe {
        let root = make_view("root");
        let host = make_view("host");
        let a = make_view("item a");
        let b = make_view("item b");
        NLAppendChild(host, a);
        NLAppendChild(host, b);
        NLAppendChild(root, host);

        solve(root, 200.0, 100.0);
        assert_eq!(NLGetFrame(a).width, 10.0);
        assert_eq!(NLGetFrame(a).height, 33.0);
        assert_eq!(NLGetFrame(b).width, 10.0);
        assert_eq!(NLGetFrame(host).height, 66.0);

        // Toggle `dir="rtl"` on `a`: `a` matches `:dir(rtl)`, sibling `b` matches `.a:dir(rtl) + .b`,
        // and ancestor `host` matches `.host:has(:dir(rtl))`.
        set_attr(a, "dir", Some("rtl"));
        solve(root, 200.0, 100.0);
        assert_eq!(NLGetFrame(a).width, 77.0);
        assert_eq!(NLGetFrame(a).height, 10.0);
        assert_eq!(NLGetFrame(b).width, 55.0);
        assert_eq!(NLGetFrame(host).height, 88.0);

        // Remove `dir` on `a`, set `dir="rtl"` on `document_root`: whole subtree becomes `:dir(rtl)`.
        set_attr(a, "dir", None);
        let doc = nuc_document_root();
        set_attr(doc, "dir", Some("rtl"));
        solve(root, 200.0, 100.0);
        assert_eq!(NLGetFrame(a).width, 77.0);
        assert_eq!(NLGetFrame(b).width, 55.0);
        assert_eq!(NLGetFrame(host).height, 88.0);

        // `dir="ltr"` on `host` overrides `document_root`'s `dir="rtl"` for its subtree.
        set_attr(host, "dir", Some("ltr"));
        solve(root, 200.0, 100.0);
        assert_eq!(NLGetFrame(a).width, 10.0);
        assert_eq!(NLGetFrame(a).height, 33.0);
        assert_eq!(NLGetFrame(b).width, 10.0);

        // Clean up `document_root` so subsequent tests on this thread start clean.
        set_attr(doc, "dir", None);
        NLDestroy(b);
        NLDestroy(a);
        NLDestroy(host);
        NLDestroy(root);
    }
}

#[test]
fn dir_auto_flag_switches_dir_pseudo_and_css_direction_does_not() {
    load(
        "
        .root { width: 200px; height: 100px; }
        .css-rtl { direction: rtl; width: 20px; height: 10px; }
        .css-rtl:dir(rtl) { width: 99px; }
        .auto { width: 10px; height: 10px; }
        .auto:dir(rtl) { width: 64px; }
        ",
    );
    unsafe {
        let root = make_view("root");
        let css_rtl = make_view("css-rtl");
        let auto_node = make_view("auto");
        NLAppendChild(root, css_rtl);
        NLAppendChild(root, auto_node);

        // CSS `direction: rtl` must NOT match `:dir(rtl)`.
        solve(root, 200.0, 100.0);
        assert_eq!(NLGetFrame(css_rtl).width, 20.0);

        // `dir="auto"` without `FLAG_AUTO_RTL` resolves to LTR, with `FLAG_AUTO_RTL` resolves to RTL.
        set_attr(auto_node, "dir", Some("auto"));
        solve(root, 200.0, 100.0);
        assert_eq!(NLGetFrame(auto_node).width, 10.0);

        nuc_node_set_flags(auto_node, FLAG_AUTO_RTL);
        solve(root, 200.0, 100.0);
        assert_eq!(NLGetFrame(auto_node).width, 64.0);

        nuc_node_set_flags(auto_node, 0);
        solve(root, 200.0, 100.0);
        assert_eq!(NLGetFrame(auto_node).width, 10.0);

        NLDestroy(auto_node);
        NLDestroy(css_rtl);
        NLDestroy(root);
    }
}

#[test]
fn logical_and_physical_declaration_order_and_cascade_keywords() {
    load(
        "
        @layer a, b;
        .root { width: 300px; height: 200px; }
        .rtl { direction: rtl; }
        .p-first { padding-left: 10px; padding-inline-start: 20px; width: 100px; height: 20px; }
        .l-first { padding-inline-start: 20px; padding-left: 10px; width: 100px; height: 20px; }
        .init-over { padding-left: 10px; padding-inline-start: initial; width: 100px; height: 20px; }
        .parent-pad { padding-left: 7px; padding-right: 19px; }
        .inherit-start { padding-inline-start: inherit; width: 100px; height: 20px; }
        @layer a { .rev { padding-left: 10px; padding-right: 14px; width: 100px; height: 20px; } }
        @layer b { .rev { padding-inline-start: 25px; padding-left: revert-layer; } }
        :root { --good: 18px; --bad: not-a-length; --dir: rtl; }
        .iacvt { padding-left: 10px; padding-inline-start: var(--bad); width: 100px; height: 20px; }
        .var-dir { direction: var(--dir); padding-inline-start: var(--good); width: 100px; height: 20px; }
        .child { width: 10px; height: 10px; }
        ",
    );
    unsafe {
        let root = make_view("root");
        // LTR checks
        let p_ltr = make_view("p-first");
        let l_ltr = make_view("l-first");
        let init_ltr = make_view("init-over");
        let rev_ltr = make_view("rev");
        let iacvt_ltr = make_view("iacvt");
        // RTL wrapper
        let rtl_wrap = make_view("rtl parent-pad");
        let p_rtl = make_view("p-first");
        let l_rtl = make_view("l-first");
        let init_rtl = make_view("init-over");
        let inh_rtl = make_view("inherit-start");
        let rev_rtl = make_view("rev");
        let iacvt_rtl = make_view("iacvt");
        let var_dir = make_view("var-dir");
        for n in [p_ltr, l_ltr, init_ltr, rev_ltr, iacvt_ltr, rtl_wrap, var_dir] {
            NLAppendChild(root, n);
        }
        for n in [p_rtl, l_rtl, init_rtl, inh_rtl, rev_rtl, iacvt_rtl] {
            NLAppendChild(rtl_wrap, n);
        }

        solve(root, 300.0, 200.0);

        // 1. `{ padding-left: 10px; padding-inline-start: 20px; }`
        let i = NLGetInsets(p_ltr);
        assert_eq!((i.left, i.right), (20.0, 0.0));
        let i = NLGetInsets(p_rtl);
        assert_eq!((i.left, i.right), (10.0, 20.0));

        // 2. `{ padding-inline-start: 20px; padding-left: 10px; }`
        let i = NLGetInsets(l_ltr);
        assert_eq!((i.left, i.right), (10.0, 0.0));
        let i = NLGetInsets(l_rtl);
        assert_eq!((i.left, i.right), (10.0, 20.0));

        // 3. CSS-wide `initial` & `inherit`
        let i = NLGetInsets(init_ltr);
        assert_eq!((i.left, i.right), (0.0, 0.0));
        let i = NLGetInsets(init_rtl);
        assert_eq!((i.left, i.right), (10.0, 0.0));
        let i = NLGetInsets(inh_rtl);
        assert_eq!((i.left, i.right), (0.0, 19.0));

        // 4. `revert-layer` interacts with resolved physical property only.
        let i = NLGetInsets(rev_ltr);
        assert_eq!((i.left, i.right), (10.0, 14.0));
        let i = NLGetInsets(rev_rtl);
        assert_eq!((i.left, i.right), (10.0, 25.0));

        // 5. IACVT `var(--bad)` resets only the resolved physical side.
        let i = NLGetInsets(iacvt_ltr);
        assert_eq!((i.left, i.right), (0.0, 0.0));
        let i = NLGetInsets(iacvt_rtl);
        assert_eq!((i.left, i.right), (10.0, 0.0));

        // 6. `direction: var(--dir)` resolves before `padding-inline-start: var(--good)`.
        let i = NLGetInsets(var_dir);
        assert_eq!((i.left, i.right), (0.0, 18.0));

        for n in [
            p_ltr, l_ltr, init_ltr, rev_ltr, iacvt_ltr, p_rtl, l_rtl, init_rtl, inh_rtl, rev_rtl,
            iacvt_rtl, rtl_wrap, var_dir, root,
        ] {
            NLDestroy(n);
        }
    }
}

#[test]
fn important_logical_beats_layout_prop_on_resolved_side_and_share_key_respects_dir() {
    load(
        "
        .root { width: 200px; height: 200px; }
        .row { display: flex; flex-direction: row; width: 200px; height: 40px; }
        .box { width: 50px; height: 20px; }
        .imp { direction: rtl; padding-inline-start: 24px !important; width: 100px; height: 20px; }
        .force-ltr { direction: ltr; }
        ",
    );
    unsafe {
        let root = make_view("root");

        // `!important` on `padding-inline-start` in RTL beats `padding-right` layout prop, not left.
        let imp = make_view("imp");
        NLSetPadding(imp, 1, 5.0, 0); // NLEdge::Right = 1 (inline layout prop)
        NLSetPadding(imp, 0, 7.0, 0); // NLEdge::Left = 0 (inline layout prop)
        NLAppendChild(root, imp);

        // Two identical siblings with same `.row` class: one gets `dir="rtl"`, the other doesn't.
        // ShareKey must NOT merge them!
        let row_ltr = make_view("row");
        let c1 = make_view("box");
        NLAppendChild(row_ltr, c1);
        let row_rtl = make_view("row");
        set_attr(row_rtl, "dir", Some("rtl"));
        let c2 = make_view("box");
        NLAppendChild(row_rtl, c2);

        // `dir="rtl"` overridden by CSS `.force-ltr { direction: ltr }` on the same element.
        let overridden = make_view("row force-ltr");
        set_attr(overridden, "dir", Some("rtl"));
        let c3 = make_view("box");
        NLAppendChild(overridden, c3);

        NLAppendChild(root, row_ltr);
        NLAppendChild(root, row_rtl);
        NLAppendChild(root, overridden);

        solve(root, 200.0, 200.0);

        let i = NLGetInsets(imp);
        assert_eq!((i.left, i.right), (7.0, 24.0));

        // LTR flex row starts child at x=0; RTL flex row starts child at x=150 (200 - 50).
        assert_eq!(NLGetFrame(c1).x, 0.0);
        assert_eq!(NLGetFrame(c2).x, 150.0);
        assert_eq!(NLGetFrame(c3).x, 0.0);

        for n in [c1, row_ltr, c2, row_rtl, c3, overridden, imp, root] {
            NLDestroy(n);
        }
    }
}

#[test]
fn direction_inherits_through_scroll_view_and_emits_paint_wire_records() {
    nuc_set_painter(Some(on_paint), Some(on_noop), Some(on_noop));
    load(
        "
        .root { width: 200px; height: 200px; }
        .rtl { direction: rtl; }
        .card { width: 100px; height: 40px; border-start-start-radius: 12px; border-inline-start: 4px solid red; }
        .txt { font-size: 16px; }
        ",
    );
    take_paint();
    unsafe {
        let root = make_view("root");
        let wrap = make_view("rtl");
        let scroll = NLCreate(1.0);
        nuc_node_set_element(scroll, SCROLL);
        NLSetFrameCallback(scroll, 101 as *mut c_void, Some(on_frame));

        let content = NLCreate(1.0);
        nuc_node_set_element(content, SCROLL_CONTENT);

        let card = make_view("card");
        NLSetFrameCallback(card, 102 as *mut c_void, Some(on_frame));

        let txt = NLCreate(1.0);
        nuc_node_set_element(txt, TEXT);
        set_class(txt, "txt");
        NLSetFrameCallback(txt, 103 as *mut c_void, Some(on_frame));
        NLSetMeasureCallback(txt, 103 as *mut c_void, Some(measure_text));

        NLAppendChild(content, card);
        NLAppendChild(content, txt);
        NLAppendChild(scroll, content);
        NLAppendChild(wrap, scroll);
        NLAppendChild(root, wrap);

        solve(root, 200.0, 200.0);
        let batches = take_paint();

        let records_of = |owner: usize| -> Vec<(StyleProp, StyleValue)> {
            batches
                .iter()
                .filter(|(o, _)| *o == owner)
                .flat_map(|(_, r)| r.iter().cloned())
                .collect()
        };

        // Both ScrollView (101) and Text (103) receive `Direction = Rtl` through ScrollViewContent.
        let scroll_rec = records_of(101);
        assert!(
            scroll_rec.contains(&(StyleProp::Direction, StyleValue::Keyword(Direction::Rtl.code()))),
            "scroll records: {scroll_rec:?}"
        );
        let txt_rec = records_of(103);
        assert!(
            txt_rec.contains(&(StyleProp::Direction, StyleValue::Keyword(Direction::Rtl.code()))),
            "text records: {txt_rec:?}"
        );
        // Card (102) in RTL resolves `border-start-start-radius` -> TopRight and `border-inline-start` -> Right.
        let card_rec = records_of(102);
        assert!(
            card_rec.contains(&(StyleProp::BorderTopRightRadius, StyleValue::Number(12.0))),
            "card records: {card_rec:?}"
        );
        assert!(
            card_rec.contains(&(StyleProp::BorderRightWidth, StyleValue::Number(4.0))),
            "card records: {card_rec:?}"
        );

        // Switching `wrap` back to LTR sends `Direction = Null` to ScrollView and Text.
        set_class(wrap, "");
        solve(root, 200.0, 200.0);
        let batches = take_paint();
        let records_of = |owner: usize| -> Vec<(StyleProp, StyleValue)> {
            batches
                .iter()
                .filter(|(o, _)| *o == owner)
                .flat_map(|(_, r)| r.iter().cloned())
                .collect()
        };
        assert!(
            records_of(101).contains(&(StyleProp::Direction, StyleValue::Null)),
            "scroll reset: {:?}",
            records_of(101)
        );
        assert!(
            records_of(103).contains(&(StyleProp::Direction, StyleValue::Null)),
            "text reset: {:?}",
            records_of(103)
        );
        // Card radius moved from TopRight to TopLeft.
        let card_rec = records_of(102);
        assert!(card_rec.contains(&(StyleProp::BorderTopLeftRadius, StyleValue::Number(12.0))));
        assert!(card_rec.contains(&(StyleProp::BorderTopRightRadius, StyleValue::Null)));

        nuc_set_painter(None, None, None);
        for n in [txt, card, content, scroll, wrap, root] {
            NLDestroy(n);
        }
    }
}

#[test]
fn rtl_scroll_view_overflow_growth_shifts_all_children_and_keeps_hoisted_abs_aligned() {
    load(
        "
        .outer { position: relative; width: 300px; height: 120px; padding-left: 20px; }
        .scroll { box-sizing: border-box; direction: rtl; display: flex; flex-direction: row; width: 200px; height: 80px; border-left: 4px solid red; border-right: 4px solid red; }
        .item { flex-shrink: 0; width: 100px; height: 60px; }
        .hoisted { position: absolute; left: 10px; top: 5px; width: 30px; height: 20px; }
        ",
    );
    unsafe {
        let outer = make_view("outer");
        let scroll = NLCreate(1.0);
        nuc_node_set_element(scroll, SCROLL);
        set_class(scroll, "scroll");

        let content = NLCreate(1.0);
        nuc_node_set_element(content, SCROLL_CONTENT);

        let c1 = make_view("item");
        let c2 = make_view("item");
        let c3 = make_view("item");
        // Hoisted absolute grandchild inside `c1` whose containing block is `outer` (outside `scroll`).
        let abs_grandchild = make_view("hoisted");
        NLAppendChild(c1, abs_grandchild);

        NLAppendChild(content, c1);
        NLAppendChild(content, c2);
        NLAppendChild(content, c3);
        NLAppendChild(scroll, content);
        NLAppendChild(outer, scroll);

        // Initial solve: viewport inner width = 200 - 8 = 192, 3 items * 100 = 300 -> scroll_width = 108.
        // Content width = 192 + 108 = 300. In RTL, c1 is rightmost [200..300], c2 [100..200], c3 [0..100].
        solve(outer, 300.0, 120.0);
        assert_eq!(NLGetFrame(content).width, 300.0);
        assert_eq!(NLGetFrame(c1).x, 200.0);
        assert_eq!(NLGetFrame(c2).x, 100.0);
        assert_eq!(NLGetFrame(c3).x, 0.0);
        // At initial scrollX = 108: scroll is at x=20, border-left=4, c1 is at x=200 in content
        // => c1's screen x = 20 + 4 + 200 - 108 = 116. `abs_grandchild` wants left=10 in `outer` (x=10)
        // => relative to `c1`, its frame.x must be 10 - 116 = -106.
        assert_eq!(NLGetFrame(abs_grandchild).x, -106.0);

        // Append a 4th item at the end, increasing overflow by 100px (scroll_width = 208, content width = 400).
        // Even though c1/c2/c3 kept identical Taffy locations relative to `scroll`, all their frames in
        // `content` MUST shift right by +100 so none overlap with c4!
        let c4 = make_view("item");
        NLAppendChild(content, c4);
        solve(outer, 300.0, 120.0);
        assert_eq!(NLGetFrame(content).width, 400.0);
        assert_eq!(NLGetFrame(c1).x, 300.0);
        assert_eq!(NLGetFrame(c2).x, 200.0);
        assert_eq!(NLGetFrame(c3).x, 100.0);
        assert_eq!(NLGetFrame(c4).x, 0.0);
        // `c1` shifted +100 inside content AND scrollX grows +100, so screen position is still 116 => -106.
        assert_eq!(NLGetFrame(abs_grandchild).x, -106.0);

        // Remove c3 and c4: total width = 200 (scroll_width = 8), frames shrink cleanly back.
        NLRemoveChild(content, c4);
        NLRemoveChild(content, c3);
        solve(outer, 300.0, 120.0);
        assert_eq!(NLGetFrame(content).width, 200.0);
        assert_eq!(NLGetFrame(c1).x, 100.0);
        assert_eq!(NLGetFrame(c2).x, 0.0);
        assert_eq!(NLGetFrame(abs_grandchild).x, -106.0);

        for n in [abs_grandchild, c4, c3, c2, c1, content, scroll, outer] {
            NLDestroy(n);
        }
    }
}

#[test]
fn explicit_ltr_emits_direction_on_paint_wire_while_default_ltr_emits_nothing() {
    nuc_set_painter(Some(on_paint), Some(on_noop), Some(on_noop));
    load(
        "
        .root { width: 200px; height: 200px; }
        .rtl { direction: rtl; }
        .css-ltr { direction: ltr; }
        .txt { font-size: 16px; }
        ",
    );
    take_paint();
    unsafe {
        let root = make_view("root");

        // 1. Default LTR text (no ancestor declares direction/dir): zero `Direction` record emitted.
        let default_txt = NLCreate(1.0);
        nuc_node_set_element(default_txt, TEXT);
        set_class(default_txt, "txt");
        NLSetFrameCallback(default_txt, 201 as *mut c_void, Some(on_frame));
        NLSetMeasureCallback(default_txt, 201 as *mut c_void, Some(measure_text));

        // 2. `<Text dir="ltr">` inside `<View dir="rtl">`: MUST emit `Direction = Ltr` on paint wire.
        let rtl_wrap = make_view("");
        set_attr(rtl_wrap, "dir", Some("rtl"));
        let dir_ltr_txt = NLCreate(1.0);
        nuc_node_set_element(dir_ltr_txt, TEXT);
        set_class(dir_ltr_txt, "txt");
        set_attr(dir_ltr_txt, "dir", Some("ltr"));
        NLSetFrameCallback(dir_ltr_txt, 202 as *mut c_void, Some(on_frame));
        NLSetMeasureCallback(dir_ltr_txt, 202 as *mut c_void, Some(measure_text));

        // 3. Plain `<Text>` inheriting `direction: ltr` from `<View class="css-ltr">` inside RTL.
        let ltr_wrap = make_view("css-ltr");
        let inherited_ltr_txt = NLCreate(1.0);
        nuc_node_set_element(inherited_ltr_txt, TEXT);
        set_class(inherited_ltr_txt, "txt");
        NLSetFrameCallback(inherited_ltr_txt, 203 as *mut c_void, Some(on_frame));
        NLSetMeasureCallback(inherited_ltr_txt, 203 as *mut c_void, Some(measure_text));

        // 4. Standalone `<Text class="txt css-ltr">` at root: explicit `direction: ltr` emits `Ltr`.
        let standalone_ltr_txt = NLCreate(1.0);
        nuc_node_set_element(standalone_ltr_txt, TEXT);
        set_class(standalone_ltr_txt, "txt css-ltr");
        NLSetFrameCallback(standalone_ltr_txt, 204 as *mut c_void, Some(on_frame));
        NLSetMeasureCallback(standalone_ltr_txt, 204 as *mut c_void, Some(measure_text));

        NLAppendChild(ltr_wrap, inherited_ltr_txt);
        NLAppendChild(rtl_wrap, dir_ltr_txt);
        NLAppendChild(rtl_wrap, ltr_wrap);
        NLAppendChild(root, default_txt);
        NLAppendChild(root, rtl_wrap);
        NLAppendChild(root, standalone_ltr_txt);

        solve(root, 200.0, 200.0);
        let batches = take_paint();
        let records_of = |owner: usize| -> Vec<(StyleProp, StyleValue)> {
            batches
                .iter()
                .filter(|(o, _)| *o == owner)
                .flat_map(|(_, r)| r.iter().cloned())
                .collect()
        };

        assert!(
            !records_of(201).iter().any(|(p, _)| *p == StyleProp::Direction),
            "default LTR must not emit Direction: {:?}",
            records_of(201)
        );
        assert!(
            records_of(202).contains(&(StyleProp::Direction, StyleValue::Keyword(Direction::Ltr.code()))),
            "dir=ltr inside RTL must emit Direction::Ltr: {:?}",
            records_of(202)
        );
        assert!(
            records_of(203).contains(&(StyleProp::Direction, StyleValue::Keyword(Direction::Ltr.code()))),
            "inherited explicit direction: ltr must emit Direction::Ltr: {:?}",
            records_of(203)
        );
        assert!(
            records_of(204).contains(&(StyleProp::Direction, StyleValue::Keyword(Direction::Ltr.code()))),
            "standalone direction: ltr must emit Direction::Ltr: {:?}",
            records_of(204)
        );

        nuc_set_painter(None, None, None);
        for n in [
            standalone_ltr_txt,
            inherited_ltr_txt,
            ltr_wrap,
            dir_ltr_txt,
            rtl_wrap,
            default_txt,
            root,
        ] {
            NLDestroy(n);
        }
    }
}

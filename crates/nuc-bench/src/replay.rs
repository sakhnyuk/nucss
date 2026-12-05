//! Replays a recorded scenario against the engine in this thread: the same calls in the same order,
//! with native measure functions that give what the harness's JS ones gave.

use std::collections::HashMap;
use std::ffi::{c_int, c_void};

use nucss_engine::Node;
use nucss_engine::css_ffi::*;
use nucss_engine::ffi::*;
use nucss_engine::motion_ffi::nuc_set_reduced_motion;

use crate::fixture::{Frame, Model, Op};

const UNDEFINED: c_int = 0;
const EXACTLY: c_int = 1;
const AT_MOST: c_int = 2;

impl Model {
    /// The size the harness's measure function gives: computed in f64 as JS does, delivered as f32
    /// as the harness's `Float32Array` delivers it.
    pub fn measure(&self, width: f32, wm: c_int, height: f32, hm: c_int) -> NLSize {
        let (w, h) = (f64::from(width), f64::from(height));
        let (mw, mh) = match *self {
            Model::Words { words, word, line } => {
                // conformance/css/measure.ts `measureWords`.
                let max = words * word;
                let min = word.min(max);
                let mw = match wm {
                    EXACTLY => w,
                    AT_MOST => min.max(max.min(w)),
                    _ => max,
                };
                let per_line = ((mw + 0.001) / word).floor().max(1.0);
                let lines = if words > 0.0 { (words / per_line).ceil() } else { 0.0 };
                let mh = if hm == EXACTLY { h } else { lines * line };
                (mw, mh)
            }
            Model::Label { words, word, line } => {
                // conformance/lib/text.ts `measureText`.
                let (mut mw, mut mh) = (0.0, 0.0);
                if words > 0.0 {
                    let available = if wm == UNDEFINED { f64::MAX } else { w };
                    let fit = ((available + 0.001) / word).floor();
                    let per_line = words.min(fit.max(1.0));
                    let lines = (words / per_line).ceil();
                    mw = per_line * word;
                    mh = lines * line;
                }
                if wm == EXACTLY {
                    mw = w;
                } else if wm == AT_MOST {
                    mw = mw.min(w);
                }
                if hm == EXACTLY {
                    mh = h;
                } else if hm == AT_MOST {
                    mh = mh.min(h);
                }
                (mw, mh)
            }
        };
        NLSize {
            width: mw as f32,
            height: mh as f32,
        }
    }

    /// The text's min-content width (`conformance/css/engine.ts`: one word).
    fn min_content(&self) -> f32 {
        match *self {
            Model::Words { words, word, .. } | Model::Label { words, word, .. } => {
                if words > 0.0 {
                    word as f32
                } else {
                    0.0
                }
            }
        }
    }
}

unsafe extern "C" fn measure(context: *mut c_void, w: f32, wm: c_int, h: f32, hm: c_int) -> NLSize {
    // SAFETY: the context is a `Model` the replay keeps alive (and in place) while its node lives.
    unsafe { (*context.cast::<Model>()).measure(w, wm, h, hm) }
}

unsafe extern "C" fn min_content(context: *mut c_void) -> f32 {
    // SAFETY: as above.
    unsafe { (*context.cast::<Model>()).min_content() }
}

thread_local! {
    /// The paint buffers the engine sent, by node id, when collecting them; and the ids of the
    /// live nodes by address, to name a buffer's node when it comes.
    static PAINT: std::cell::RefCell<Option<Vec<(u32, Vec<u8>)>>> = const { std::cell::RefCell::new(None) };
    static IDS: std::cell::RefCell<HashMap<usize, u32>> = std::cell::RefCell::new(HashMap::new());
}

/// A view's frame callback: the host's work is not the engine's, so nothing.
unsafe extern "C" fn frame(_: *mut c_void, _: f32, _: f32, _: f32, _: f32) {}

unsafe extern "C" fn paint(n: *mut Node, bytes: *const u8, len: usize) -> bool {
    PAINT.with(|p| {
        if let Some(list) = p.borrow_mut().as_mut()
            && let Some(id) = IDS.with(|ids| ids.borrow().get(&(n as usize)).copied())
        {
            // SAFETY: the engine gives `len` readable bytes for the call.
            let b = if len == 0 { Vec::new() } else { unsafe { std::slice::from_raw_parts(bytes, len) }.to_vec() };
            list.push((id, b));
        }
    });
    true
}
unsafe extern "C" fn node_hook(_: *mut Node) {}

/// One scenario's engine state on this thread: its nodes, its texts' models, its stylesheets.
pub struct Replay {
    pub nodes: Vec<*mut Node>,
    models: HashMap<u64, Box<Model>>,
    sheets: Vec<Vec<u8>>,
    /// Viewport of the last solve, and its root.
    pub root: Option<u32>,
    pub size: (f32, f32),
    pub environment: Option<([f32; 8], bool)>,
    collecting: bool,
    /// The document root's id, when the recording took it: the engine's node, not destroyed here.
    doc: Option<usize>,
}

impl Replay {
    /// Compiles the scenario's stylesheets and registers the painter. One replay per thread at a
    /// time: the engine's state is per thread.
    pub fn new(sheets: &[String]) -> Result<Replay, String> {
        let sheets = sheets
            .iter()
            .map(|css| {
                let compiled = css_compiler::compile(&[("scenario.css", css.as_str())])
                    .map_err(|e| format!("the scenario's CSS doesn't compile: {e:?}"))?;
                postcard::to_allocvec(&compiled.sheet).map_err(|e| e.to_string())
            })
            .collect::<Result<Vec<_>, String>>()?;
        nuc_set_node_painter(Some(paint), Some(node_hook), Some(node_hook));
        Ok(Replay {
            nodes: Vec::new(),
            models: HashMap::new(),
            sheets,
            root: None,
            size: (f32::NAN, f32::NAN),
            environment: None,
            collecting: false,
            doc: None,
        })
    }

    pub fn node(&self, id: u32) -> *mut Node {
        self.nodes.get(id as usize).copied().unwrap_or(std::ptr::null_mut())
    }

    /// Runs one call. `on_apply` is told after every `NLApplyLayout`.
    pub fn run(&mut self, op: &Op) {
        macro_rules! n {
            ($id:expr) => {
                self.node($id)
            };
        }
        // SAFETY: every node id names a node this replay created and hasn't destroyed (the
        // recording's order), all on this thread: the contract's preconditions.
        unsafe {
            match op {
                Op::Create(id, scale) => {
                    let node = NLCreate(*scale);
                    // Every node is a view's in an app, with a frame callback whose context is its
                    // owner (the painter's paint goes to it): bound here when the harness doesn't.
                    NLSetFrameCallback(node, (u64::from(*id) + 1 << 32) as *mut c_void, Some(frame));
                    let i = *id as usize;
                    if self.nodes.len() <= i {
                        self.nodes.resize(i + 1, std::ptr::null_mut());
                    }
                    self.nodes[i] = node;
                    if self.collecting {
                        IDS.with(|ids| ids.borrow_mut().insert(node as usize, *id));
                    }
                }
                Op::Destroy(id) => {
                    if self.collecting {
                        IDS.with(|ids| ids.borrow_mut().remove(&(n!(*id) as usize)));
                    }
                    NLDestroy(n!(*id));
                    self.nodes[*id as usize] = std::ptr::null_mut();
                }
                Op::Append(p, c) => NLAppendChild(n!(*p), n!(*c)),
                Op::Insert(p, c, b) => NLInsertBefore(n!(*p), n!(*c), n!(*b)),
                Op::Remove(p, c) => NLRemoveChild(n!(*p), n!(*c)),
                Op::Solve(r, w, h) => {
                    self.root = Some(*r);
                    self.size = (*w, *h);
                    NLSolve(n!(*r), *w, *h);
                }
                Op::Apply(r) => NLApplyLayout(n!(*r)),
                Op::MarkDirty(id) => NLMarkDirty(n!(*id)),
                Op::Scale(id, s) => NLSetScale(n!(*id), *s),
                Op::Hidden(id, h) => NLSetHidden(n!(*id), *h),
                Op::F(g, id, v) => g(n!(*id), *v),
                Op::FU(g, id, v, u) => g(n!(*id), *v, *u),
                Op::I(g, id, v) => g(n!(*id), *v),
                Op::EFU(g, id, e, v, u) => g(n!(*id), *e, *v, *u),
                Op::EF(g, id, e, v) => g(n!(*id), *e, *v),
                Op::FrameCallback(id, ctx) => NLSetFrameCallback(n!(*id), *ctx as *mut c_void, Some(frame)),
                Op::MeasureCallback(id, ctx) => {
                    let m = self.model(*ctx);
                    NLSetMeasureCallback(n!(*id), m, Some(measure));
                }
                Op::MinContent(id, ctx) => {
                    let m = self.model(*ctx);
                    nuc_node_set_min_content(n!(*id), m, Some(min_content));
                }
                Op::Measure(ctx, model) => {
                    // In place: a node that measures with this context keeps its pointer.
                    **self.models.entry(*ctx).or_insert_with(|| Box::new(*model)) = *model;
                }
                Op::Sheet(i) => {
                    let bytes = &self.sheets[*i];
                    let status = nuc_set_stylesheet(bytes.as_ptr(), bytes.len());
                    assert_eq!(status, 0, "the engine refused a compiled stylesheet");
                }
                Op::Environment(e, dark) => {
                    self.environment = Some((*e, *dark));
                    nuc_set_environment(e[0], e[1], *dark, e[3], e[4], e[5], e[6], e[7]);
                }
                Op::ReducedMotion(r) => nuc_set_reduced_motion(*r),
                Op::Painter => {}
                Op::Element(id, code) => nuc_node_set_element(n!(*id), *code),
                Op::Class(id, cls) => nuc_node_set_class_name(n!(*id), cls.as_ptr().cast(), cls.len()),
                Op::States(id, bits) => nuc_node_set_states(n!(*id), *bits),
                Op::Flags(id, bits) => nuc_node_set_flags(n!(*id), *bits),
                Op::Attribute(id, name, value) => nuc_node_set_attribute(
                    n!(*id),
                    name.as_ptr().cast(),
                    name.len(),
                    value.as_ptr().cast(),
                    value.len(),
                ),
                Op::InlineMask(id, mask) => nuc_node_set_inline_mask(n!(*id), *mask),
                Op::Display(id, d) => nuc_node_set_display(n!(*id), *d),
                Op::DocumentRoot(id) => {
                    let i = *id as usize;
                    if self.nodes.len() <= i {
                        self.nodes.resize(i + 1, std::ptr::null_mut());
                    }
                    // The engine's own node: not the replay's to destroy (`destroy_all`).
                    self.nodes[i] = nuc_document_root();
                    self.doc = Some(i);
                }
            }
        }
    }

    fn model(&mut self, ctx: u64) -> *mut c_void {
        let b = self
            .models
            .entry(ctx)
            .or_insert_with(|| Box::new(Model::Words { words: 0.0, word: 30.0, line: 20.0 }));
        (&mut **b as *mut Model).cast()
    }

    /// A node's frame as the harness read it: `NLGetFrame`, plus `offset`'s x and y.
    pub fn frame(&self, node: u32, offset: Option<u32>) -> Frame {
        // SAFETY: live nodes of this replay, on this thread.
        let f = unsafe { NLGetFrame(self.node(node)) };
        let mut out = [f.x, f.y, f.width, f.height];
        if let Some(o) = offset {
            // SAFETY: as above.
            let c = unsafe { NLGetFrame(self.node(o)) };
            out[0] += c.x;
            out[1] += c.y;
        }
        out
    }

    /// Solves and applies at the last viewport.
    pub fn solve(&mut self) {
        if let Some(r) = self.root {
            let (w, h) = self.size;
            // SAFETY: as in `run`.
            unsafe {
                NLSolve(self.node(r), w, h);
                NLApplyLayout(self.node(r));
            }
        }
    }

    /// Live nodes.
    pub fn live(&self) -> impl Iterator<Item = (u32, *mut Node)> + '_ {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| !n.is_null())
            .map(|(i, n)| (i as u32, *n))
    }

    /// Destroys every live node, newest first.
    pub fn destroy_all(&mut self) {
        if let Some(d) = self.doc.take() {
            self.nodes[d] = std::ptr::null_mut();
        }
        for n in self.nodes.iter_mut().rev() {
            if !n.is_null() {
                // SAFETY: a live node of this replay, on this thread.
                unsafe { NLDestroy(*n) };
                *n = std::ptr::null_mut();
            }
        }
        self.root = None;
    }

    /// Keeps the paint buffers the engine sends for nodes created from now on (`take_paint`
    /// returns them, by node id).
    pub fn collect_paint(&mut self, on: bool) {
        self.collecting = on;
        PAINT.with(|p| *p.borrow_mut() = on.then(Vec::new));
        IDS.with(|ids| ids.borrow_mut().clear());
    }

    pub fn take_paint(&self) -> Vec<(u32, Vec<u8>)> {
        PAINT.with(|p| p.borrow_mut().as_mut().map(std::mem::take).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_as_chrome_lays_them_out() {
        let m = Model::Words { words: 3.0, word: 30.0, line: 20.0 };
        let s = m.measure(50.0, AT_MOST, f32::NAN, UNDEFINED);
        assert_eq!((s.width, s.height), (50.0, 60.0));
        let s = m.measure(f32::NAN, UNDEFINED, f32::NAN, UNDEFINED);
        assert_eq!((s.width, s.height), (90.0, 20.0));
        // An exact fit stays on one line (the 0.001 slack).
        let s = m.measure(90.0, AT_MOST, f32::NAN, UNDEFINED);
        assert_eq!((s.width, s.height), (90.0, 20.0));
        assert_eq!(m.min_content(), 30.0);
    }

    #[test]
    fn words_as_a_label_measures_them() {
        let m = Model::Label { words: 8.0, word: 30.0, line: 20.0 };
        let s = m.measure(f32::NAN, UNDEFINED, f32::NAN, UNDEFINED);
        assert_eq!((s.width, s.height), (240.0, 20.0));
        let s = m.measure(100.0, AT_MOST, f32::NAN, UNDEFINED);
        assert_eq!((s.width, s.height), (90.0, 60.0));
        let s = m.measure(100.0, EXACTLY, 30.0, AT_MOST);
        assert_eq!((s.width, s.height), (100.0, 30.0));
    }
}

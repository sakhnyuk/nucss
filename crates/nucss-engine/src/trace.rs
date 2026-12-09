//! Where the engine's time goes: timed phases and counters, for `nuc-bench` (crates/nuc-bench,
//! docs/internals/BENCH.md).
//!
//! Everything here is compiled only with the cargo feature `trace`, which is off by default and
//! which only `nuc-bench` turns on (its own feature `trace`). Without it the macros below expand
//! to nothing, so the engine an app links has no trace code at all.
//!
//! - [`span!`]`(phase, kind)`: times the rest of the enclosing block as `phase`.
//! - [`lap!`]: one timer that moves from phase to phase through a sequence of steps
//!   (`lap!(start t = phase, kind)`, then `lap!(t => next_phase)`), so consecutive steps of one
//!   function need no blocks of their own.
//! - [`count!`]`(counter)` / `count!(counter, n)`: adds to a counter.
//! - [`per_node!`]`(table, node)`: counts one event of a node (how often each node is laid out
//!   by each algorithm, how often each text is measured); reported as a distribution over nodes.
//!
//! Times are *self* times: a phase entered inside another one is subtracted from the outer one,
//! so the phases of one run add up to the time the outermost one took. Every enter and exit reads
//! the clock (`Instant`, ~20–40 ns on macOS), so tracing costs time; `nuc-bench` reports that
//! cost beside the numbers (the same run without the feature).

/// Times the rest of the enclosing block as a phase, for one kind of node (or none).
macro_rules! span {
    ($phase:expr) => {
        #[cfg(feature = "trace")]
        let _trace_span = $crate::trace::Span::enter($phase, $crate::trace::Kind::None);
    };
    ($phase:expr, $kind:expr) => {
        #[cfg(feature = "trace")]
        let _trace_span = $crate::trace::Span::enter($phase, $kind);
    };
}

/// A timer that moves through consecutive phases of one function (see the module's text).
macro_rules! lap {
    (start $t:ident = $phase:expr, $kind:expr) => {
        #[cfg(feature = "trace")]
        let mut $t = $crate::trace::Span::enter($phase, $kind);
    };
    ($t:ident => $phase:expr) => {
        #[cfg(feature = "trace")]
        $t.next($phase);
    };
}

/// Times the rest of the enclosing block as a phase when `cond` holds (evaluated only when tracing).
macro_rules! span_if {
    ($cond:expr, $phase:expr, $kind:expr) => {
        #[cfg(feature = "trace")]
        let _trace_span = ($cond).then(|| $crate::trace::Span::enter($phase, $kind));
    };
}

/// Adds to a counter (1 unless given).
macro_rules! count {
    ($counter:expr) => {
        #[cfg(feature = "trace")]
        $crate::trace::add($counter, 1);
    };
    ($counter:expr, $n:expr) => {
        #[cfg(feature = "trace")]
        $crate::trace::add($counter, $n as u64);
    };
}

/// Counts one event of one node in a per-node table.
macro_rules! per_node {
    ($table:expr, $node:expr) => {
        #[cfg(feature = "trace")]
        $crate::trace::per_node($table, $node as usize);
    };
}

/// One run of a layout algorithm on a node: counters by run mode, and the per-node table.
macro_rules! algorithm {
    ($phase:expr, $mode:expr, $node:expr) => {
        #[cfg(feature = "trace")]
        $crate::trace::algorithm($phase, $mode, usize::from($node));
    };
}

/// A lookup in the layout cache.
macro_rules! cache {
    ($mode:expr, $hit:expr) => {
        #[cfg(feature = "trace")]
        $crate::trace::cache($mode, $hit);
    };
}

/// The kind of a node, for the per-kind split of a phase (evaluated only when tracing).
macro_rules! kind_of {
    ($k:ident = $node:expr) => {
        #[cfg(feature = "trace")]
        let $k = $crate::trace::Kind::of($node);
    };
}

/// Adds an event to the call log (`imp::log`) when it is on; the expression is evaluated only then.
macro_rules! log_event {
    ($event:expr) => {
        #[cfg(feature = "trace")]
        $crate::trace::log(|| $event);
    };
}

pub(crate) use {algorithm, cache, count, kind_of, lap, log_event, per_node, span, span_if};

#[cfg(feature = "trace")]
pub use imp::*;

#[cfg(feature = "trace")]
mod imp {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::hash::{BuildHasherDefault, Hasher};
    use std::time::Instant;

    /// Node addresses as keys: a multiplicative hash (std's SipHash costs more than the event
    /// it counts).
    #[derive(Default)]
    struct AddressHasher(u64);
    impl Hasher for AddressHasher {
        fn finish(&self) -> u64 {
            self.0
        }
        fn write(&mut self, bytes: &[u8]) {
            for b in bytes {
                self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
            }
        }
        fn write_usize(&mut self, n: usize) {
            self.0 = (n as u64 >> 3).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        }
    }
    type Table = HashMap<usize, u32, BuildHasherDefault<AddressHasher>>;

    use crate::node::Node;

    macro_rules! names {
        ($(#[$m:meta])* $vis:vis enum $name:ident { $($(#[$vm:meta])* $v:ident = $s:literal,)* }) => {
            $(#[$m])*
            $vis enum $name { $($(#[$vm])* $v,)* }
            impl $name {
                /// Every value, in declaration order.
                pub const ALL: &'static [$name] = &[$($name::$v,)*];
                /// Its name in reports.
                pub fn name(self) -> &'static str {
                    match self { $($name::$v => $s,)* }
                }
            }
        };
    }

    names! {
        /// A stage of the engine's work.
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
        pub enum Phase {
            /// `NLSolve` outside the phases below (cascade bookkeeping, the root's style).
            Solve = "solve",
            /// `nuc_set_stylesheet`: decoding and indexing the sheet.
            SheetLoad = "sheet load",
            /// `nuc_set_environment` and the like: what `@media` and the units read.
            Environment = "environment",
            /// The restyle walk itself: which nodes are due.
            Restyle = "restyle walk",
            /// Selector matching of one node.
            Match = "matching",
            /// Looking up a style an earlier node of the pass already computed.
            Share = "style sharing",
            /// Ordering the matched rules and collecting their declarations.
            Cascade = "cascade",
            /// Custom properties: computing them, and `var()` substitution.
            Vars = "variables",
            /// Font size and the declarations turned into the Taffy style.
            Values = "css → layout style",
            /// The visual properties (`css-paint`) computed from the cascade.
            PaintStyle = "paint style",
            /// Transitions, animations, `@starting-style` decided in the cascade.
            Motion = "motion (cascade)",
            /// A computed style taken by the node: the paint diff and what it hands down.
            TakeStyle = "take style + paint diff",
            /// Size-query containers: their conditions and whether they moved.
            Containers = "containers",
            /// Texts whose metrics changed told to measure again.
            Texts = "text refresh",
            /// Paint buffers sent to the host's painter (time inside the painter included).
            Deliver = "paint delivery",
            /// Block layout of one container (Taffy).
            Block = "taffy block",
            /// Flexbox layout of one container (Taffy).
            Flex = "taffy flex",
            /// Grid layout of one container (Taffy).
            Grid = "taffy grid",
            /// A leaf's layout (Taffy), its measure callback excluded.
            Leaf = "taffy leaf",
            /// `display: none` subtrees (Taffy).
            Hidden = "taffy hidden",
            /// Absolutely positioned children of one container (Taffy).
            OutOfFlow = "taffy out-of-flow",
            /// The host's measure callback (time inside the host included).
            Measure = "measure callback",
            /// `NLApplyLayout`: snapping, frame callbacks (time inside the host included).
            Apply = "frame delivery",
            /// Paint that needs the box (`paint_after_layout`), after a node's frame changed.
            PaintAfterLayout = "paint after layout",
            /// `nuc_motion_tick`: one frame of motion.
            MotionTick = "motion tick",
        }
    }

    names! {
        /// What a node is, for the per-kind split of the per-node phases.
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
        pub enum Kind {
            /// Not a node's work (a pass, a whole tree).
            None = "-",
            /// One of NitroUI's own components (no `NUCElement`).
            Nitro = "nitro",
            View = "View",
            Text = "Text",
            ScrollView = "ScrollView",
            Image = "Image",
            TextInput = "TextInput",
            /// A scroll view's content view.
            ScrollContent = "ScrollContent",
        }
    }

    impl Kind {
        pub(crate) fn of(node: &Node) -> Kind {
            use css_schema::catalog::component as c;
            if node.css.anonymous() {
                return Kind::ScrollContent;
            }
            match node.css.element {
                None => Kind::Nitro,
                Some(e) if e == c::BOX => Kind::View,
                Some(e) if e == c::TEXT => Kind::Text,
                Some(e) if e == c::SCROLL => Kind::ScrollView,
                Some(e) if e == c::IMAGE => Kind::Image,
                Some(e) if e == c::TEXT_FIELD => Kind::TextInput,
                Some(_) => Kind::View,
            }
        }
    }

    names! {
        /// A count of events.
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
        pub enum Counter {
            Solves = "solves",
            /// Layout passes of all solves (more than one when size-query containers moved).
            LayoutPasses = "layout passes",
            /// Nodes whose style was computed (or taken from a shared one).
            Restyled = "nodes restyled",
            /// Of those, the ones that took an earlier node's style.
            Shared = "nodes shared",
            /// Rules a node's matching returned, summed over nodes.
            RulesMatched = "rules matched",
            CacheHitSize = "layout cache hit (size)",
            CacheMissSize = "layout cache miss (size)",
            CacheHitLayout = "layout cache hit (layout)",
            CacheMissLayout = "layout cache miss (layout)",
            BlockSize = "block runs (size)",
            BlockLayout = "block runs (layout)",
            FlexSize = "flex runs (size)",
            FlexLayout = "flex runs (layout)",
            GridSize = "grid runs (size)",
            GridLayout = "grid runs (layout)",
            LeafSize = "leaf runs (size)",
            LeafLayout = "leaf runs (layout)",
            /// A size kept under another height bound reused (Yoga's rule, nodes without CSS).
            BoundedReuse = "bounded size reused",
            /// Measure callbacks into the host.
            MeasureCalls = "measure calls",
            /// Measurements reused under compatible constraints instead of a callback.
            MeasureReused = "measurements reused",
            /// Frame callbacks into the host.
            Frames = "frames delivered",
            /// Paint buffers sent to the host's painter.
            PaintBuffers = "paint buffers",
            /// Bytes of those buffers.
            PaintBytes = "paint bytes",
        }
    }

    names! {
        /// A per-node table: how many times each node had an event.
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
        pub enum PerNode {
            Block = "block runs per node",
            Flex = "flex runs per node",
            Grid = "grid runs per node",
            Leaf = "leaf runs per node",
            /// Measure callbacks per measured node (text).
            Measure = "measure calls per text",
            /// Restyles per node.
            Restyle = "restyles per node",
        }
    }

    const PHASES: usize = Phase::ALL.len();
    const KINDS: usize = Kind::ALL.len();

    struct Open {
        phase: Phase,
        kind: Kind,
        start: Instant,
        /// Time of phases entered inside this one since `start`.
        inner: u64,
    }

    struct State {
        stack: Vec<Open>,
        self_ns: [[u64; KINDS]; PHASES],
        calls: [u64; PHASES],
        /// Time of the outermost entries of each phase (a phase entered inside itself, as a
        /// flex container inside a flex container, counts once).
        inclusive_ns: [u64; PHASES],
        depth: [u32; PHASES],
        counters: Vec<u64>,
        per_node: Vec<Table>,
    }

    impl State {
        fn new() -> State {
            State {
                stack: Vec::with_capacity(64),
                self_ns: [[0; KINDS]; PHASES],
                calls: [0; PHASES],
                inclusive_ns: [0; PHASES],
                depth: [0; PHASES],
                counters: vec![0; Counter::ALL.len()],
                per_node: vec![Table::default(); PerNode::ALL.len()],
            }
        }

        /// Closes the top entry's current segment at `now`: its self time and its share of
        /// the parent's inner time. `leave` says the entry ends (else it continues as a lap).
        fn close(&mut self, now: Instant, leave: bool) {
            let Some(top) = self.stack.last_mut() else {
                return;
            };
            let elapsed = now.duration_since(top.start).as_nanos() as u64;
            let own = elapsed.saturating_sub(top.inner);
            let (p, k) = (top.phase as usize, top.kind as usize);
            self.self_ns[p][k] += own;
            self.depth[p] -= 1;
            if self.depth[p] == 0 {
                self.inclusive_ns[p] += elapsed;
            }
            if leave {
                if let Some(o) = self.stack.pop()
                    && o.kind == Kind::None
                {
                    hook(o.phase, false);
                }
            } else {
                top.start = now;
                top.inner = 0;
            }
            if let Some(parent) = self.stack.last_mut() {
                parent.inner += elapsed;
            }
        }

        fn open(&mut self, phase: Phase, kind: Kind, now: Instant) {
            if kind == Kind::None {
                hook(phase, true);
            }
            self.calls[phase as usize] += 1;
            self.depth[phase as usize] += 1;
            self.stack.push(Open {
                phase,
                kind,
                start: now,
                inner: 0,
            });
        }
    }

    thread_local! {
        static STATE: RefCell<State> = RefCell::new(State::new());
        static HOOKS: std::cell::Cell<Option<(Hook, Hook)>> = const { std::cell::Cell::new(None) };
    }

    /// A host's interval marker: a phase's number and its name (NUL-terminated, static).
    pub type Hook = unsafe extern "C" fn(phase: u8, name: *const std::ffi::c_char);

    fn names() -> &'static [std::ffi::CString] {
        static NAMES: std::sync::OnceLock<Vec<std::ffi::CString>> = std::sync::OnceLock::new();
        NAMES.get_or_init(|| Phase::ALL.iter().map(|p| std::ffi::CString::new(p.name()).expect("no NUL")).collect())
    }

    /// Tells the host's hooks a stage-wide phase (one not of a single node) began or ended:
    /// `os_signpost` intervals on iOS, `android.os.Trace` sections on Android, so Instruments and
    /// Perfetto show the phases nuc-bench reports.
    fn hook(phase: Phase, begin: bool) {
        if let Some((b, e)) = HOOKS.with(std::cell::Cell::get) {
            let name = names()[phase as usize].as_ptr();
            // SAFETY: the host registered these for exactly these calls, on this thread.
            unsafe { if begin { b(phase as u8, name) } else { e(phase as u8, name) } }
        }
    }

    /// Registers the host's interval hooks (both, or none to stop). Only in an engine built with
    /// the `trace` feature: a host looks the symbol up at run time (`dlsym`) and finds nothing in
    /// an engine built for users.
    #[unsafe(no_mangle)]
    pub extern "C" fn nuc_trace_set_hooks(begin: Option<Hook>, end: Option<Hook>) {
        HOOKS.with(|h| h.set(begin.zip(end)));
    }

    /// What was recorded since the last take, as JSON (`{"phases":[…],"counters":{…}}`), and
    /// starts again from zero. Free it with `nuc_trace_free`.
    #[unsafe(no_mangle)]
    pub extern "C" fn nuc_trace_take_json() -> *mut std::ffi::c_char {
        let r = take();
        let mut out = String::from("{\"phases\":[");
        for (i, p) in r.phases.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&format!(
                "{{\"name\":\"{}\",\"calls\":{},\"self_ns\":{},\"inclusive_ns\":{}}}",
                p.phase.name(),
                p.calls,
                p.self_ns,
                p.inclusive_ns
            ));
        }
        out.push_str("],\"counters\":{");
        for (i, (c, n)) in r.counters.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&format!("\"{}\":{n}", c.name()));
        }
        out.push_str("}}");
        std::ffi::CString::new(out).expect("no NUL").into_raw()
    }

    /// Frees a string `nuc_trace_take_json` returned.
    ///
    /// # Safety
    ///
    /// `s` came from `nuc_trace_take_json` and is freed once.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn nuc_trace_free(s: *mut std::ffi::c_char) {
        if !s.is_null() {
            // SAFETY: the caller's contract.
            drop(unsafe { std::ffi::CString::from_raw(s) });
        }
    }

    /// An entered phase; leaving the block leaves it.
    #[must_use]
    pub struct Span(());

    impl Span {
        pub(crate) fn enter(phase: Phase, kind: Kind) -> Span {
            STATE.with(|s| s.borrow_mut().open(phase, kind, Instant::now()));
            Span(())
        }

        /// Ends the current phase and starts `phase` (a lap: same kind, same nesting).
        pub(crate) fn next(&mut self, phase: Phase) {
            let now = Instant::now();
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                let kind = s.stack.last().map_or(Kind::None, |o| o.kind);
                // The parent's inner time takes the closed segment; the new one opens with a
                // fresh start, as a sibling.
                s.close(now, true);
                s.open(phase, kind, now);
            });
        }
    }

    impl Drop for Span {
        fn drop(&mut self) {
            let now = Instant::now();
            STATE.with(|s| s.borrow_mut().close(now, true));
        }
    }

    pub(crate) fn add(counter: Counter, n: u64) {
        STATE.with(|s| s.borrow_mut().counters[counter as usize] += n);
    }

    pub(crate) fn per_node(table: PerNode, node: usize) {
        STATE.with(|s| {
            *s.borrow_mut().per_node[table as usize]
                .entry(node)
                .or_insert(0) += 1
        });
    }

    pub(crate) fn algorithm(phase: Phase, mode: taffy::RunMode, node: usize) {
        let layout = mode == taffy::RunMode::PerformLayout;
        let (size_c, layout_c, table) = match phase {
            Phase::Block => (Counter::BlockSize, Counter::BlockLayout, PerNode::Block),
            Phase::Flex => (Counter::FlexSize, Counter::FlexLayout, PerNode::Flex),
            Phase::Grid => (Counter::GridSize, Counter::GridLayout, PerNode::Grid),
            _ => (Counter::LeafSize, Counter::LeafLayout, PerNode::Leaf),
        };
        add(if layout { layout_c } else { size_c }, 1);
        per_node(table, node);
    }

    pub(crate) fn cache(mode: taffy::RunMode, hit: bool) {
        let layout = mode == taffy::RunMode::PerformLayout;
        add(
            match (layout, hit) {
                (false, true) => Counter::CacheHitSize,
                (false, false) => Counter::CacheMissSize,
                (true, true) => Counter::CacheHitLayout,
                (true, false) => Counter::CacheMissLayout,
            },
            1,
        );
    }

    /// How a layout call was answered (the call log, [`log_start`]).
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum Answer {
        /// Taffy's layout cache held it.
        Cache,
        /// A size kept under another height bound (Yoga's rule, a node without CSS).
        Bounded,
        /// Computed by this algorithm.
        Ran(Phase),
    }

    /// One event of the call log: every layout call and every measurement, in order.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum Event {
        /// A layout call reached a node: the inputs as its parent's algorithm asked, and as
        /// they were asked of Taffy after the engine's adjustments (`fitted`).
        Enter {
            node: usize,
            asked: taffy::LayoutInput,
            fitted: taffy::LayoutInput,
        },
        /// The call ended.
        Leave {
            node: usize,
            answer: Answer,
            size: taffy::Size<f32>,
        },
        /// A text's measurement: the constraints, the size, and whether it was an earlier
        /// measurement reused (Yoga's rule) rather than a callback.
        Measure {
            node: usize,
            width: f32,
            width_mode: i32,
            height: f32,
            height_mode: i32,
            size: (f32, f32),
            reused: bool,
        },
        /// A text's min-content width asked of its view.
        MinContent { node: usize, width: f32 },
    }

    thread_local! {
        static LOG: RefCell<Option<Vec<Event>>> = const { RefCell::new(None) };
    }

    /// Starts the call log of this thread (empty); [`log_take`] ends it.
    pub fn log_start() {
        LOG.with(|l| *l.borrow_mut() = Some(Vec::new()));
    }

    /// Ends the call log and returns its events (none when it wasn't started).
    pub fn log_take() -> Vec<Event> {
        LOG.with(|l| l.borrow_mut().take()).unwrap_or_default()
    }

    /// Adds an event when the log is on; `event` is built only then.
    pub(crate) fn log(event: impl FnOnce() -> Event) {
        LOG.with(|l| {
            if let Some(events) = l.borrow_mut().as_mut() {
                events.push(event());
            }
        });
    }

    /// The node and every node below it, in document order (the log's events name nodes by
    /// address).
    ///
    /// # Safety
    ///
    /// `root` and every node below it are live, on this thread.
    pub unsafe fn subtree(root: *mut Node) -> Vec<usize> {
        let mut out = vec![root as usize];
        let mut i = 0;
        while i < out.len() {
            // SAFETY: the caller's contract.
            let n = unsafe { &*(out[i] as *const Node) };
            out.extend(n.children.iter().map(|&c| c as usize));
            i += 1;
        }
        out
    }

    /// One phase's totals since the last [`take`].
    #[derive(Clone, Debug, PartialEq)]
    pub struct PhaseStat {
        pub phase: Phase,
        pub calls: u64,
        /// Self time, ns: the phase's own time, phases entered inside it excluded.
        pub self_ns: u64,
        /// Self time per [`Kind`] (index = `Kind as usize`), ns.
        pub by_kind: Vec<(Kind, u64)>,
        /// Time of its outermost entries, phases inside it included, ns.
        pub inclusive_ns: u64,
    }

    /// The distribution of one per-node table.
    #[derive(Clone, Debug, PartialEq, Default)]
    pub struct Distribution {
        /// Nodes with at least one event.
        pub nodes: u64,
        pub events: u64,
        pub max: u32,
        pub p50: u32,
        pub p90: u32,
        pub p99: u32,
    }

    /// Everything recorded since the last [`take`] (or the start of the thread).
    #[derive(Clone, Debug, PartialEq, Default)]
    pub struct Report {
        /// Phases that were entered at least once, in [`Phase::ALL`] order.
        pub phases: Vec<PhaseStat>,
        pub counters: Vec<(Counter, u64)>,
        pub per_node: Vec<(PerNode, Distribution)>,
    }

    impl Report {
        /// A phase's stats, if it was entered.
        pub fn phase(&self, phase: Phase) -> Option<&PhaseStat> {
            self.phases.iter().find(|p| p.phase == phase)
        }
        pub fn counter(&self, counter: Counter) -> u64 {
            self.counters
                .iter()
                .find(|(c, _)| *c == counter)
                .map_or(0, |(_, n)| *n)
        }
        pub fn distribution(&self, table: PerNode) -> Distribution {
            self.per_node
                .iter()
                .find(|(t, _)| *t == table)
                .map_or_else(Distribution::default, |(_, d)| d.clone())
        }
    }

    fn distribution(map: &Table) -> Distribution {
        let mut v: Vec<u32> = map.values().copied().collect();
        if v.is_empty() {
            return Distribution::default();
        }
        v.sort_unstable();
        let at = |q: f64| v[(((v.len() - 1) as f64) * q).round() as usize];
        Distribution {
            nodes: v.len() as u64,
            events: v.iter().map(|&n| u64::from(n)).sum(),
            max: *v.last().expect("not empty"),
            p50: at(0.5),
            p90: at(0.9),
            p99: at(0.99),
        }
    }

    /// What one span (enter and leave) costs on this thread now, in ns: the clock read twice and
    /// the bookkeeping. Times many spans, then forgets them. A report's spans (its phases' calls)
    /// times this is what tracing added to it, measured in the same process and moment.
    pub fn calibrate() -> f64 {
        const N: u32 = 200_000;
        take();
        let t = Instant::now();
        for _ in 0..N {
            let _s = Span::enter(Phase::Leaf, Kind::None);
        }
        let ns = t.elapsed().as_nanos() as f64 / f64::from(N);
        take();
        ns
    }

    /// Returns what was recorded and starts again from zero. Phases still open (a `take` from
    /// inside the engine) keep running into the next report.
    pub fn take() -> Report {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let phases = Phase::ALL
                .iter()
                .filter(|p| s.calls[**p as usize] > 0)
                .map(|&p| PhaseStat {
                    phase: p,
                    calls: s.calls[p as usize],
                    self_ns: s.self_ns[p as usize].iter().sum(),
                    by_kind: Kind::ALL
                        .iter()
                        .map(|&k| (k, s.self_ns[p as usize][k as usize]))
                        .filter(|(_, ns)| *ns > 0)
                        .collect(),
                    inclusive_ns: s.inclusive_ns[p as usize],
                })
                .collect();
            let counters = Counter::ALL
                .iter()
                .map(|&c| (c, s.counters[c as usize]))
                .collect();
            let per_node = PerNode::ALL
                .iter()
                .map(|&t| (t, distribution(&s.per_node[t as usize])))
                .collect();
            let stack = std::mem::take(&mut s.stack);
            let depth = s.depth;
            *s = State::new();
            s.stack = stack;
            s.depth = depth;
            Report {
                phases,
                counters,
                per_node,
            }
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::time::Duration;

        fn busy(d: Duration) {
            let t = Instant::now();
            while t.elapsed() < d {
                std::hint::spin_loop();
            }
        }

        #[test]
        fn nested_time_is_taken_out_of_the_outer_phase() {
            take();
            {
                span!(Phase::Flex);
                busy(Duration::from_millis(2));
                {
                    span!(Phase::Leaf);
                    busy(Duration::from_millis(4));
                }
                busy(Duration::from_millis(2));
            }
            let r = take();
            let flex = r.phase(Phase::Flex).expect("flex entered");
            let leaf = r.phase(Phase::Leaf).expect("leaf entered");
            assert_eq!((flex.calls, leaf.calls), (1, 1));
            // Busy waits give lower bounds (a busy machine only adds); the split is exact: the
            // outer phase's own time and the inner one's add up to the outer one's whole time.
            assert!(leaf.self_ns >= 4_000_000, "{}", leaf.self_ns);
            assert!(flex.self_ns >= 4_000_000, "{}", flex.self_ns);
            let whole = flex.self_ns + leaf.inclusive_ns;
            assert!(
                flex.inclusive_ns.abs_diff(whole) < 50_000,
                "{} vs {whole}",
                flex.inclusive_ns
            );
        }

        #[test]
        fn a_phase_inside_itself_counts_once_inclusively() {
            take();
            {
                span!(Phase::Flex);
                busy(Duration::from_millis(1));
                {
                    span!(Phase::Flex);
                    busy(Duration::from_millis(1));
                }
            }
            let r = take();
            let flex = r.phase(Phase::Flex).expect("flex entered");
            assert_eq!(flex.calls, 2);
            // Self times add up to the outer entry; the inclusive time is that entry's alone.
            let diff = flex.inclusive_ns.abs_diff(flex.self_ns);
            assert!(
                diff < 50_000,
                "inclusive {} self {}",
                flex.inclusive_ns,
                flex.self_ns
            );
        }

        #[test]
        fn laps_split_one_timer_into_consecutive_phases() {
            take();
            {
                span!(Phase::Restyle);
                lap!(start t = Phase::Match, Kind::Text);
                busy(Duration::from_millis(1));
                lap!(t => Phase::Cascade);
                busy(Duration::from_millis(2));
                lap!(t => Phase::Match);
                busy(Duration::from_millis(1));
                drop(t);
                busy(Duration::from_millis(1));
            }
            let r = take();
            let ns = |p: Phase| r.phase(p).map_or(0, |s| s.self_ns);
            assert!(ns(Phase::Match) >= 2_000_000, "{}", ns(Phase::Match));
            assert!(ns(Phase::Cascade) >= 2_000_000, "{}", ns(Phase::Cascade));
            assert!(ns(Phase::Restyle) >= 1_000_000, "{}", ns(Phase::Restyle));
            let whole = r.phase(Phase::Restyle).expect("entered").inclusive_ns;
            let parts = ns(Phase::Match) + ns(Phase::Cascade) + ns(Phase::Restyle);
            assert!(whole.abs_diff(parts) < 50_000, "{whole} vs {parts}");
            let m = r.phase(Phase::Match).expect("entered");
            assert_eq!(m.calls, 2);
            assert_eq!(m.by_kind.len(), 1);
            assert_eq!(m.by_kind[0].0, Kind::Text);
        }

        /// What one span and one per-node event cost (`--release --ignored --nocapture`).
        #[test]
        #[ignore]
        fn cost() {
            const N: usize = 1_000_000;
            take();
            let t = Instant::now();
            for _ in 0..N {
                span!(Phase::Leaf, Kind::View);
            }
            let span = t.elapsed().as_nanos() as f64 / N as f64;
            let t = Instant::now();
            for i in 0..N {
                per_node!(PerNode::Leaf, (i % 5000) * 64);
            }
            let event = t.elapsed().as_nanos() as f64 / N as f64;
            let t = Instant::now();
            for _ in 0..N {
                std::hint::black_box(Instant::now());
            }
            let clock = t.elapsed().as_nanos() as f64 / N as f64;
            take();
            println!("span {span:.1} ns, per-node event {event:.1} ns, clock read {clock:.1} ns");
        }

        thread_local! {
            static SEEN: RefCell<Vec<(u8, bool)>> = const { RefCell::new(Vec::new()) };
        }
        unsafe extern "C" fn began(p: u8, _: *const std::ffi::c_char) {
            SEEN.with(|s| s.borrow_mut().push((p, true)));
        }
        unsafe extern "C" fn ended(p: u8, _: *const std::ffi::c_char) {
            SEEN.with(|s| s.borrow_mut().push((p, false)));
        }

        #[test]
        fn hooks_see_stage_phases_only_and_json_reads_back() {
            take();
            nuc_trace_set_hooks(Some(began), Some(ended));
            {
                span!(Phase::Solve);
                span!(Phase::Leaf, Kind::View);
            }
            nuc_trace_set_hooks(None, None);
            let seen = SEEN.with(|s| s.borrow().clone());
            assert_eq!(seen, vec![(Phase::Solve as u8, true), (Phase::Solve as u8, false)]);
            let json = nuc_trace_take_json();
            // SAFETY: just returned.
            let text = unsafe { std::ffi::CStr::from_ptr(json) }.to_str().unwrap().to_owned();
            unsafe { nuc_trace_free(json) };
            assert!(text.starts_with("{\"phases\":[{\"name\":\"solve\",\"calls\":1"), "{text}");
            assert!(text.contains("\"taffy leaf\""), "{text}");
            assert!(text.ends_with("}}"), "{text}");
        }

        #[test]
        fn counters_and_per_node_tables() {
            take();
            count!(Counter::MeasureCalls);
            count!(Counter::MeasureCalls, 2);
            for node in [1usize, 1, 1, 2, 3] {
                per_node!(PerNode::Measure, node);
            }
            let r = take();
            assert_eq!(r.counter(Counter::MeasureCalls), 3);
            let d = r.distribution(PerNode::Measure);
            assert_eq!((d.nodes, d.events, d.max, d.p50), (3, 5, 3, 1));
            assert_eq!(take().counter(Counter::MeasureCalls), 0);
        }
    }
}

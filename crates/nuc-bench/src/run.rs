//! One scenario on its own thread (the engine's state is per thread): replayed once with every
//! frame checked, then its build and first layout repeated, then operations on the live tree.

use std::time::Instant;

use nucss_engine::ffi::*;
use serde::{Deserialize, Serialize};

use crate::fixture::{self, Check, Frame, Op, Scenario, Source};
use crate::replay::Replay;
use crate::trace::{self, Trace};

/// How a scenario's frames compare with what they should be.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    /// Every frame as expected (or as at export, for a scenario expected from the engine itself).
    Ok,
    /// A frame that differed from its expectation at export and differs the same way now.
    Known,
    /// A frame that differed from its expectation at export matches it now.
    Fixed,
    /// A frame that differed from its expectation at export differs another way now.
    Changed,
    /// A frame that matched its expectation at export (or the engine's own frame, for a
    /// scenario expected from the engine) doesn't now.
    Regressed,
}

impl Verdict {
    pub fn fails(self) -> bool {
        matches!(self, Verdict::Changed | Verdict::Regressed)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Difference {
    pub pass: usize,
    pub label: String,
    pub verdict: Verdict,
    pub actual: Frame,
    pub expected: Option<Frame>,
    pub golden: Frame,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Correctness {
    pub checked: usize,
    pub ok: usize,
    pub known: usize,
    pub fixed: usize,
    pub changed: usize,
    pub regressed: usize,
    /// Frames bit-equal to the engine's own at export (all of them when the engine is the one the
    /// fixtures were exported from: the replay's faithfulness check).
    pub golden_exact: usize,
    /// The first differences, worst first.
    pub differences: Vec<Difference>,
}

impl Correctness {
    pub fn verdict(&self) -> Verdict {
        if self.regressed > 0 {
            Verdict::Regressed
        } else if self.changed > 0 {
            Verdict::Changed
        } else if self.fixed > 0 {
            Verdict::Fixed
        } else if self.known > 0 {
            Verdict::Known
        } else {
            Verdict::Ok
        }
    }
}

/// Repeated timings of one operation.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Timing {
    pub op: String,
    pub samples_ns: Vec<u64>,
    /// The engine's phases and counters of the sample nearest the median (`--features trace`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace: Option<Trace>,
}

/// The paint the engine sent for a node whose values are checked, for check-values.ts.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Paint {
    pub label: String,
    /// Its frame's size when its pass was laid out (values.ts's `fromEngine` resolves radii with it).
    pub size: [f32; 2],
    /// Each buffer in hex, in the order they came.
    pub buffers: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Outcome {
    pub name: String,
    pub group: String,
    pub source: Source,
    pub nodes: usize,
    pub correctness: Correctness,
    pub timings: Vec<Timing>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paint: Vec<Paint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped: Option<String>,
}

pub struct Options {
    pub reps: usize,
    /// Time the operations on the live tree too (not only the build and first layout).
    pub operations: bool,
}

fn close(a: Frame, b: Frame, tolerance: f32) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= tolerance || (x.is_nan() && y.is_nan()))
}

fn judge(c: &Check, actual: Frame, tolerance: f32) -> Verdict {
    let as_golden = close(actual, c.golden, tolerance);
    match c.expect {
        None => {
            if as_golden {
                Verdict::Ok
            } else {
                Verdict::Regressed
            }
        }
        Some(e) => {
            let now = close(actual, e, tolerance);
            let then = close(c.golden, e, tolerance);
            match (then, now) {
                (true, true) => Verdict::Ok,
                (true, false) => Verdict::Regressed,
                (false, true) => Verdict::Fixed,
                (false, false) if as_golden => Verdict::Known,
                (false, false) => Verdict::Changed,
            }
        }
    }
}

/// Times `f` once, with the engine's trace taken around it.
fn sample(f: impl FnOnce()) -> (u64, Option<Trace>) {
    trace::reset();
    let t = Instant::now();
    f();
    let ns = t.elapsed().as_nanos() as u64;
    (ns, trace::take())
}

struct Samples {
    op: String,
    list: Vec<(u64, Option<Trace>)>,
}

impl Samples {
    fn new(op: &str) -> Samples {
        Samples { op: op.to_owned(), list: Vec::new() }
    }
    fn push(&mut self, s: (u64, Option<Trace>)) {
        self.list.push(s);
    }
    fn finish(self) -> Timing {
        let mut order: Vec<usize> = (0..self.list.len()).collect();
        order.sort_by_key(|&i| self.list[i].0);
        let median = order.get(order.len() / 2).copied();
        let trace = median.and_then(|i| self.list[i].1.clone());
        Timing {
            op: self.op,
            samples_ns: self.list.into_iter().map(|(ns, _)| ns).collect(),
            trace,
        }
    }
}

/// Where the recording's teardown (its trailing `NLDestroy`s) starts: the replay tears down itself.
fn teardown_start(ops: &[Op]) -> usize {
    let mut i = ops.len();
    while i > 0 && matches!(ops[i - 1], Op::Destroy(_)) {
        i -= 1;
    }
    i
}

/// Runs one scenario on the calling thread (which must be a fresh one: the engine keeps a
/// stylesheet and caches per thread).
pub fn run(sc: &Scenario, opts: &Options) -> Outcome {
    let mut out = Outcome {
        name: sc.name.clone(),
        group: sc.group.clone(),
        source: sc.source,
        nodes: 0,
        correctness: Correctness::default(),
        timings: Vec::new(),
        paint: Vec::new(),
        skipped: sc.error.clone(),
    };
    if sc.error.is_some() {
        return out;
    }
    let ops = match fixture::decode_all(&sc.ops) {
        Ok(o) => o,
        Err(e) => {
            out.skipped = Some(format!("bad fixture: {e}"));
            return out;
        }
    };
    let mut replay = match Replay::new(&sc.sheets) {
        Ok(r) => r,
        Err(e) => {
            out.skipped = Some(e);
            return out;
        }
    };
    let end = teardown_start(&ops);
    let first_solve = ops.iter().position(|o| matches!(o, Op::Solve(..))).unwrap_or(end);
    let first_apply = ops[first_solve..end]
        .iter()
        .position(|o| matches!(o, Op::Apply(_)))
        .map_or(end, |i| first_solve + i + 1);

    // The stylesheet loads before the tree is built: timed on their own.
    let sheets_end = ops[..first_solve]
        .iter()
        .rposition(|o| matches!(o, Op::Sheet(_)))
        .map_or(0, |i| i + 1);

    // Pass 0: every frame checked after every layout (untimed), and the paint of the nodes whose
    // values are checked collected.
    let valued: std::collections::HashMap<u32, &str> = sc.values.iter().map(|v| (v.1, v.0.as_str())).collect();
    let mut sizes: std::collections::HashMap<u32, [f32; 2]> = std::collections::HashMap::new();
    replay.collect_paint(!valued.is_empty());
    let mut pass = 0;
    for op in &ops[..end] {
        replay.run(op);
        if matches!(op, Op::Apply(_)) {
            if pass == 0 {
                out.nodes = replay.live().count();
            }
            check(sc, &replay, pass, &mut out.correctness);
            for c in sc.checks.get(pass).into_iter().flatten() {
                if valued.contains_key(&c.node) {
                    let f = replay.frame(c.node, None);
                    sizes.insert(c.node, [f[2], f[3]]);
                }
            }
            pass += 1;
        }
    }
    if !valued.is_empty() {
        let mut by_node: std::collections::BTreeMap<u32, Vec<String>> = std::collections::BTreeMap::new();
        for (id, bytes) in replay.take_paint() {
            if valued.contains_key(&id) {
                by_node.entry(id).or_default().push(bytes.iter().map(|b| format!("{b:02x}")).collect());
            }
        }
        out.paint = sc
            .values
            .iter()
            .map(|v| Paint {
                label: v.0.clone(),
                size: sizes.get(&v.1).copied().unwrap_or([0.0, 0.0]),
                buffers: by_node.remove(&v.1).unwrap_or_default(),
            })
            .collect();
        replay.collect_paint(false);
    }

    // Then the build, the first layout and the later commits, `reps` times each from scratch.
    let mut sheet = Samples::new("sheet load");
    let mut build = Samples::new("build");
    let mut first = Samples::new("first layout");
    let mut steps = Samples::new("later commits");
    // Every node destroyed, children before parents (the app's unmount, without NitroUI's views).
    let mut unmount = Samples::new("unmount (every node destroyed)");
    let range = |replay: &mut Replay, r: std::ops::Range<usize>| {
        for op in &ops[r] {
            replay.run(op);
        }
    };
    for _ in 0..opts.reps.max(1) {
        unmount.push(sample(|| replay.destroy_all()));
        if sheets_end > 0 {
            sheet.push(sample(|| range(&mut replay, 0..sheets_end)));
        }
        build.push(sample(|| range(&mut replay, sheets_end..first_solve)));
        first.push(sample(|| range(&mut replay, first_solve..first_apply)));
        if first_apply < end {
            steps.push(sample(|| range(&mut replay, first_apply..end)));
        }
    }
    for s in [sheet, build, first, steps, unmount] {
        if !s.list.is_empty() {
            out.timings.push(s.finish());
        }
    }
    if opts.operations {
        operations(sc, &mut replay, opts.reps.max(1), &mut out.timings);
    }
    replay.destroy_all();
    out.correctness.differences.sort_by(|a, b| b.verdict.cmp(&a.verdict));
    out.correctness.differences.truncate(5);
    out
}

fn check(sc: &Scenario, replay: &Replay, pass: usize, c: &mut Correctness) {
    let Some(checks) = sc.checks.get(pass) else {
        return;
    };
    for chk in checks {
        let actual = replay.frame(chk.node, chk.offset);
        c.checked += 1;
        if actual.iter().zip(chk.golden).all(|(a, g)| a.to_bits() == g.to_bits() || (a.is_nan() && g.is_nan())) {
            c.golden_exact += 1;
        }
        let v = judge(chk, actual, sc.tolerance);
        match v {
            Verdict::Ok => c.ok += 1,
            Verdict::Known => c.known += 1,
            Verdict::Fixed => c.fixed += 1,
            Verdict::Changed => c.changed += 1,
            Verdict::Regressed => c.regressed += 1,
        }
        if v != Verdict::Ok && v != Verdict::Known {
            c.differences.push(Difference {
                pass,
                label: chk.label.clone(),
                verdict: v,
                actual,
                expected: chk.expect,
                golden: chk.golden,
            });
        }
    }
}

/// The operations on the live tree, each `reps` times.
fn operations(sc: &Scenario, replay: &mut Replay, reps: usize, timings: &mut Vec<Timing>) {
    if replay.root.is_none() {
        return;
    }
    let mut unchanged = Samples::new("unchanged solve");
    for _ in 0..reps {
        unchanged.push(sample(|| replay.solve()));
    }
    timings.push(unchanged.finish());

    let live: Vec<_> = replay.live().map(|(_, n)| n).collect();
    let mut dirty = Samples::new("relayout all");
    for _ in 0..reps {
        dirty.push(sample(|| {
            for &n in &live {
                // SAFETY: live nodes of this replay, on this thread.
                unsafe { NLMarkDirty(n) };
            }
            replay.solve();
        }));
    }
    timings.push(dirty.finish());

    if !sc.sheets.is_empty() {
        let mut restyle = Samples::new("restyle all (sheet reloaded)");
        for _ in 0..reps {
            restyle.push(sample(|| {
                replay.run(&Op::Sheet(sc.sheets.len() - 1));
                replay.solve();
            }));
        }
        timings.push(restyle.finish());
    }

    let (w, h) = replay.size;
    if w.is_finite() {
        let mut resize = Samples::new("window resize");
        let env = replay.environment;
        let set = |replay: &mut Replay, width: f32| {
            if let Some((mut e, dark)) = env {
                e[0] = width;
                replay.run(&Op::Environment(e, dark));
            }
            replay.size = (width, h);
            replay.solve();
        };
        for _ in 0..reps {
            resize.push(sample(|| set(replay, w + 30.0)));
            set(replay, w);
        }
        timings.push(resize.finish());
    }

    // A node of the parent with the most children: removed and appended again.
    let parent = replay
        .live()
        // SAFETY: live nodes of this replay, on this thread.
        .max_by_key(|(_, n)| unsafe { NLChildCount(*n) })
        .map(|(_, n)| n);
    if let Some(p) = parent
        // SAFETY: as above.
        && unsafe { NLChildCount(p) } > 1
    {
        // SAFETY: as above.
        let last = unsafe {
            let mut c = NLFirstChild(p);
            while !NLNextSibling(c).is_null() {
                c = NLNextSibling(c);
            }
            c
        };
        let mut edit = Samples::new("remove + append a child");
        for _ in 0..reps {
            edit.push(sample(|| {
                // SAFETY: as above.
                unsafe { NLRemoveChild(p, last) };
                replay.solve();
                // SAFETY: as above.
                unsafe { NLAppendChild(p, last) };
                replay.solve();
            }));
        }
        timings.push(edit.finish());
    }

    for (name, named) in &sc.named.0 {
        let (Ok(apply), Ok(undo)) = (fixture::decode_all(&named.apply), fixture::decode_all(&named.undo)) else {
            continue;
        };
        let mut s = Samples::new(name);
        for _ in 0..reps {
            s.push(sample(|| {
                for op in &apply {
                    replay.run(op);
                }
                replay.solve();
            }));
            for op in &undo {
                replay.run(op);
            }
            replay.solve();
        }
        timings.push(s.finish());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A root with one 40 x 20 child laid out at 100 x 100, as a recording; `expect` is the child's
    /// expected frame, `golden` its frame at export.
    fn scenario(expect: &str, golden: &str) -> Scenario {
        let json = format!(
            r#"{{"name":"t","group":"chrome","source":"chrome","tolerance":0.05,"sheets":[],
            "ops":[["NLCreate",0,1],["NLCreate",1,1],["NLSetWidth",1,40,0],["NLSetHeight",1,20,0],
                   ["NLAppendChild",0,1],["NLSolve",0,100,100],["NLApplyLayout",0]],
            "checks":[[["root",0,-1,0,0,100,100,"="],["child",1,-1,{golden},{expect}]]],
            "named":{{"wider":{{"do":[["NLSetWidth",1,50,0]],"undo":[["NLSetWidth",1,40,0]]}}}}}}"#
        );
        serde_json::from_str(&json).expect("a scenario")
    }

    fn run_alone(sc: Scenario, reps: usize) -> Outcome {
        std::thread::spawn(move || run(&sc, &Options { reps, operations: true }))
            .join()
            .expect("no panic")
    }

    #[test]
    fn frames_as_expected_are_ok_and_every_operation_is_timed() {
        let o = run_alone(scenario("0,0,40,20", "0,0,40,20"), 3);
        assert_eq!(o.correctness.checked, 2);
        assert_eq!(o.correctness.verdict(), Verdict::Ok);
        assert_eq!(o.correctness.golden_exact, 2);
        let ops: Vec<&str> = o.timings.iter().map(|t| t.op.as_str()).collect();
        for op in ["build", "first layout", "unchanged solve", "relayout all", "window resize", "wider"] {
            assert!(ops.contains(&op), "{op} not timed: {ops:?}");
        }
        assert!(o.timings.iter().all(|t| t.samples_ns.len() == 3));
    }

    #[test]
    fn a_wrong_frame_fails() {
        // Expected 30 wide, and 30 wide at export: the engine's 40 now is a regression.
        let o = run_alone(scenario("0,0,30,20", "0,0,30,20"), 1);
        assert_eq!(o.correctness.verdict(), Verdict::Regressed);
        assert!(o.correctness.verdict().fails());
        assert_eq!(o.correctness.differences[0].label, "child");
    }

    #[test]
    fn known_fixed_and_changed_differences() {
        // Wrong at export the same way as now: known.
        let known = run_alone(scenario("0,0,30,20", "0,0,40,20"), 1);
        assert_eq!(known.correctness.verdict(), Verdict::Known);
        assert!(!known.correctness.verdict().fails());
        // Wrong at export, right now: fixed.
        let fixed = run_alone(scenario("0,0,40,20", "0,0,35,20"), 1);
        assert_eq!(fixed.correctness.verdict(), Verdict::Fixed);
        // Wrong at export, wrong another way now: changed.
        let changed = run_alone(scenario("0,0,30,20", "0,0,35,20"), 1);
        assert_eq!(changed.correctness.verdict(), Verdict::Changed);
        assert!(changed.correctness.verdict().fails());
    }

    #[test]
    fn the_run_file_round_trips() {
        let o = run_alone(scenario("0,0,40,20", "0,0,40,20"), 2);
        let json = serde_json::to_string(&o).unwrap();
        let back: Outcome = serde_json::from_str(&json).unwrap();
        assert_eq!(back.timings.len(), o.timings.len());
        assert_eq!(back.correctness.checked, 2);
    }
}

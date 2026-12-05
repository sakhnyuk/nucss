//! The human tables.

use std::process::ExitCode;
use std::time::Duration;

use crate::RunFile;
use crate::run::{Outcome, Timing, Verdict};
use crate::stats::summary;
use crate::trace::{self, Trace};

/// A scenario shown on its own (the cards, an app run's lists); the harness groups are shown as totals.
pub fn individual(o: &Outcome) -> bool {
    o.name.starts_with("cards") || !["chrome", "m1", "tailwind"].contains(&o.group.as_str())
}

pub fn ms(ns: f64) -> String {
    let v = ns / 1e6;
    if v >= 100.0 {
        format!("{v:.1}")
    } else if v >= 1.0 {
        format!("{v:.2}")
    } else if v >= 0.01 {
        format!("{v:.3}")
    } else {
        format!("{v:.4}")
    }
}

fn verdict_name(v: Verdict) -> &'static str {
    match v {
        Verdict::Ok => "ok",
        Verdict::Known => "known difference",
        Verdict::Fixed => "FIXED",
        Verdict::Changed => "CHANGED",
        Verdict::Regressed => "REGRESSED",
    }
}

/// Whether the run has a frame that fails its check, or a scenario its fixture couldn't give.
pub fn failing(file: &RunFile) -> bool {
    file.scenarios.iter().any(|o| {
        o.correctness.verdict().fails() || o.skipped.as_deref().is_some_and(|s| s.starts_with("bad fixture"))
    })
}

/// Group totals: per operation, the sum over the group's scenarios of each repeat (repeat i of
/// every scenario added up), so a total has a spread like a single scenario's.
pub fn group_samples(outcomes: &[&Outcome]) -> Vec<Timing> {
    let mut out: Vec<Timing> = Vec::new();
    for o in outcomes {
        for t in &o.timings {
            match out.iter_mut().find(|x| x.op == t.op) {
                Some(x) => {
                    for (i, s) in t.samples_ns.iter().enumerate() {
                        if i < x.samples_ns.len() {
                            x.samples_ns[i] += s;
                        }
                    }
                    if let (Some(into), Some(tr)) = (x.trace.as_mut(), t.trace.as_ref()) {
                        trace::add(into, tr);
                    }
                }
                None => out.push(t.clone()),
            }
        }
    }
    out
}

fn timing_rows(timings: &[Timing]) {
    println!("| operation | median ms | p10–p90 ms | n |");
    println!("|---|---:|---:|---:|");
    for t in timings {
        let s = summary(&t.samples_ns);
        println!("| {} | {} | {}–{} | {} |", t.op, ms(s.median), ms(s.p10), ms(s.p90), s.n);
    }
}

fn phases(t: &Trace, total_ns: f64) {
    let mut p = t.phases.clone();
    p.sort_by_key(|x| std::cmp::Reverse(x.self_ns));
    println!("| phase (with tracing) | self ms | share | calls | by kind |");
    println!("|---|---:|---:|---:|---|");
    for x in &p {
        let kinds: Vec<String> = x
            .by_kind
            .iter()
            .filter(|(k, _)| k != "-")
            .map(|(k, ns)| format!("{k} {}", ms(*ns as f64)))
            .collect();
        println!(
            "| {} | {} | {:.0} % | {} | {} |",
            x.name,
            ms(x.self_ns as f64),
            100.0 * x.self_ns as f64 / total_ns.max(1.0),
            x.calls,
            kinds.join(", ")
        );
    }
    let counters: Vec<String> = t
        .counters
        .iter()
        .filter(|(_, n)| *n > 0)
        .map(|(c, n)| format!("{c} {n}"))
        .collect();
    println!("\ncounters: {}", counters.join(" · "));
    if !t.per_node.is_empty() {
        let d: Vec<String> = t
            .per_node
            .iter()
            .map(|d| format!("{}: {} nodes, max {}, p50 {}, p99 {}", d.name, d.nodes, d.max, d.p50, d.p99))
            .collect();
        println!("per node: {}", d.join(" · "));
    }
}

/// The traced median beside the untraced run's median of the same operation. Two runs taken one
/// after the other: when the machine's load changed between them their difference isn't
/// tracing's, and a traced run faster than the untraced one (tracing only adds work) says so.
fn against_untraced(traced: f64, untraced: f64) -> String {
    if traced < untraced {
        return format!(
            "; untraced {} ms: not comparable, the untraced run was slower (the machine's load changed between the runs)",
            ms(untraced)
        );
    }
    format!("; untraced {} ms, tracing adds {:+.0} %", ms(untraced), 100.0 * (traced - untraced) / untraced.max(1.0))
}

/// Tracing's own cost in a traced run: its spans times one span's cost, measured in the same
/// process (`RunFile::span_ns`), as a share of the traced time.
fn own_cost(tr: &Trace, span_ns: Option<f64>, traced: f64) -> String {
    let Some(c) = span_ns else {
        return String::new();
    };
    let spans: u64 = tr.phases.iter().map(|p| p.calls).sum();
    let ns = spans as f64 * c;
    format!(
        "; its {spans} spans ≈ {} ms of tracing ({c:.0} ns each), {:.0} % of the traced time",
        ms(ns),
        100.0 * ns / traced.max(1.0)
    )
}

/// The untraced run's median of the same operation, to show tracing's cost.
type Untraced<'a> = Option<&'a [Timing]>;

fn phase_block(title: &str, timings: &[Timing], which: &str, untraced: Untraced, span_ns: Option<f64>) {
    if which == "none" {
        return;
    }
    for t in timings {
        if which == "first" && t.op != "first layout" {
            continue;
        }
        if let Some(tr) = &t.trace {
            let total: u64 = tr.phases.iter().map(|p| p.self_ns).sum();
            let cost = untraced
                .and_then(|u| u.iter().find(|x| x.op == t.op))
                .map(|u| against_untraced(summary(&t.samples_ns).median, summary(&u.samples_ns).median))
                .unwrap_or_default();
            let own = own_cost(tr, span_ns, total as f64);
            println!("\n**{title} — {}**, phases of the median repeat ({} ms traced{own}{cost})\n", t.op, ms(total as f64));
            phases(tr, total as f64);
        }
    }
}

pub fn print(file: &RunFile, which_phases: &str, elapsed: Duration, untraced: Option<&RunFile>) {
    let same = |name: &str| untraced.and_then(|u| u.scenarios.iter().find(|o| o.name == name)).map(|o| o.timings.as_slice());
    println!(
        "nuc-bench {} — {} repeats, trace {}, repository {}{}, NitroUI {}, {}",
        file.mode,
        file.reps,
        if file.trace { "on (times include its cost)" } else { "off" },
        &file.repository[..file.repository.len().min(12)],
        if file.dirty { " + uncommitted engine changes" } else { "" },
        &file.nitro_ui[..file.nitro_ui.len().min(12)],
        file.machine,
    );
    println!("machine load (1 min) {:.1} at start, {:.1} at end", file.load[0], file.load[1]);
    if file.lock_seen {
        println!("WARNING: the measurement lock existed at start: another job may have loaded the machine");
    }
    for f in &file.fixtures {
        println!(
            "fixtures {}: exported {} from {}{}, Chrome {}",
            f.group,
            &f.date[..f.date.len().min(10)],
            &f.repository[..f.repository.len().min(12)],
            if f.dirty { " (dirty)" } else { "" },
            f.chrome
        );
    }

    // Correctness first.
    println!("\n## Correctness\n");
    println!("| group | scenarios | ok | known difference | fixed | changed | regressed | skipped | frames checked |");
    println!("|---|---:|---:|---:|---:|---:|---:|---:|---:|");
    for group in crate::GROUPS {
        let list: Vec<&Outcome> = file.scenarios.iter().filter(|o| o.group == group).collect();
        if list.is_empty() {
            continue;
        }
        let count = |v: Verdict| list.iter().filter(|o| o.skipped.is_none() && o.correctness.verdict() == v).count();
        let skipped = list.iter().filter(|o| o.skipped.is_some()).count();
        let frames: usize = list.iter().map(|o| o.correctness.checked).sum();
        println!(
            "| {group} | {} | {} | {} | {} | {} | {} | {skipped} | {frames} |",
            list.len(),
            count(Verdict::Ok),
            count(Verdict::Known),
            count(Verdict::Fixed),
            count(Verdict::Changed),
            count(Verdict::Regressed),
        );
    }
    let notable: Vec<&Outcome> = file
        .scenarios
        .iter()
        .filter(|o| matches!(o.correctness.verdict(), Verdict::Fixed | Verdict::Changed | Verdict::Regressed))
        .collect();
    for o in &notable {
        let v = o.correctness.verdict();
        let d = o.correctness.differences.first();
        let detail = d.map_or(String::new(), |d| {
            let f = |q: [f32; 4]| format!("[{} {} {} {}]", q[0], q[1], q[2], q[3]);
            format!(
                " — pass {}, {}: now {}, expected {}, at export {}",
                d.pass,
                d.label,
                f(d.actual),
                d.expected.map_or("—".into(), f),
                f(d.golden)
            )
        });
        println!("- {}: **{}**{detail}", o.name, verdict_name(v));
    }
    for o in file.scenarios.iter().filter(|o| o.skipped.is_some()) {
        println!("- {}: skipped ({})", o.name, o.skipped.as_deref().unwrap_or(""));
    }

    // Timings: the cards one by one, the harness groups as totals.
    println!("\n## Speed (ms)");
    for o in file.scenarios.iter().filter(|o| individual(o) && o.skipped.is_none()) {
        println!("\n### {} ({} nodes)\n", o.name, o.nodes);
        timing_rows(&o.timings);
        phase_block(&o.name, &o.timings, which_phases, same(&o.name), file.span_ns);
    }
    for group in ["chrome", "m1", "tailwind"] {
        let list: Vec<&Outcome> = file.scenarios.iter().filter(|o| o.group == group && !individual(o) && o.skipped.is_none()).collect();
        if list.is_empty() {
            continue;
        }
        let nodes: usize = list.iter().map(|o| o.nodes).sum();
        let totals = group_samples(&list);
        println!("\n### {group}: all {} scenarios added up ({nodes} nodes)\n", list.len());
        timing_rows(&totals);
        let base = untraced.map(|u| {
            let names: Vec<&str> = list.iter().map(|o| o.name.as_str()).collect();
            let l: Vec<&Outcome> = u.scenarios.iter().filter(|o| names.contains(&o.name.as_str())).collect();
            group_samples(&l)
        });
        phase_block(&format!("{group} total"), &totals, which_phases, base.as_deref(), file.span_ns);
    }
    println!("\n(run took {:.1} s)", elapsed.as_secs_f64());
}

/// The phase tables alone (a traced run beside an untraced one).
pub fn print_phases(file: &RunFile, which_phases: &str, untraced: Option<&RunFile>) {
    let same = |name: &str| untraced.and_then(|u| u.scenarios.iter().find(|o| o.name == name)).map(|o| o.timings.as_slice());
    println!("\n## Phases (a build with the engine's trace on; its times include tracing's cost)");
    println!(
        "machine load (1 min) {:.1} → {:.1} in this run{}",
        file.load[0],
        file.load[1],
        untraced.map_or(String::new(), |u| format!(", {:.1} → {:.1} in the untraced one", u.load[0], u.load[1]))
    );
    for o in file.scenarios.iter().filter(|o| individual(o) && o.skipped.is_none()) {
        phase_block(&o.name, &o.timings, which_phases, same(&o.name), file.span_ns);
    }
    for group in ["chrome", "m1", "tailwind"] {
        let list: Vec<&Outcome> = file.scenarios.iter().filter(|o| o.group == group && !individual(o) && o.skipped.is_none()).collect();
        if list.is_empty() {
            continue;
        }
        let totals = group_samples(&list);
        let base = untraced.map(|u| {
            let names: Vec<&str> = list.iter().map(|o| o.name.as_str()).collect();
            let l: Vec<&Outcome> = u.scenarios.iter().filter(|o| names.contains(&o.name.as_str())).collect();
            group_samples(&l)
        });
        phase_block(&format!("{group} total"), &totals, which_phases, base.as_deref(), file.span_ns);
    }
}

/// `nuc-bench verify`: every frame of the replay bit-equal to the harness's own at export.
pub fn verify(file: &RunFile) -> ExitCode {
    let mut bad = 0;
    let (mut frames, mut exact) = (0, 0);
    for o in &file.scenarios {
        if o.skipped.is_some() {
            continue;
        }
        frames += o.correctness.checked;
        exact += o.correctness.golden_exact;
        if o.correctness.golden_exact != o.correctness.checked {
            bad += 1;
            if bad <= 10 {
                println!(
                    "{}: {} of {} frames differ from the export's",
                    o.name,
                    o.correctness.checked - o.correctness.golden_exact,
                    o.correctness.checked
                );
            }
        }
    }
    println!("verify: {exact} of {frames} frames bit-equal to the harnesses' at export; {bad} scenarios differ");
    if bad == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A measured tailwind total: traced 0.382 ms, untraced 0.782 ms, the untraced run taken
    /// while builds loaded the machine. Tracing only adds work: a traced run faster than the untraced one says the
    /// machine changed between the two runs, not that tracing costs −51 %.
    #[test]
    fn a_traced_run_faster_than_the_untraced_one_gives_no_cost() {
        let text = against_untraced(382_000.0, 782_000.0);
        assert!(!text.contains('-') && !text.contains('−'), "{text}");
        assert!(text.contains("not comparable"), "{text}");
    }

    #[test]
    fn a_traced_run_slower_than_the_untraced_one_gives_the_cost() {
        assert!(against_untraced(1_500_000.0, 1_000_000.0).contains("+50 %"));
    }
}

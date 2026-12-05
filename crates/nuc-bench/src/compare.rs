//! `nuc-bench compare base.json new.json`: per scenario and operation, whether the new run is
//! faster, slower or the same, from both runs' repeats.
//!
//! A difference is called only when the medians differ by more than both runs' interquartile
//! range and the Mann–Whitney U test over the repeats gives p < 0.01; anything less is `same`.
//! The harness groups (chrome, m1) are compared as totals, repeat by repeat (report.rs).

use std::path::Path;

use crate::report::{group_samples, individual, ms};
use crate::run::{Outcome, Timing};
use crate::stats::{mann_whitney, summary};
use crate::RunFile;

const P: f64 = 0.01;

pub fn load(path: &Path) -> Result<RunFile, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Call {
    Faster,
    Slower,
    Same,
}

pub fn decide(a: &[u64], b: &[u64]) -> (Call, f64, f64) {
    let (sa, sb) = (summary(a), summary(b));
    let p = mann_whitney(a, b);
    let spread = (sa.q3 - sa.q1).max(sb.q3 - sb.q1);
    let delta = sb.median - sa.median;
    let call = if delta.abs() > spread && p < P {
        if delta < 0.0 { Call::Faster } else { Call::Slower }
    } else {
        Call::Same
    };
    (call, p, delta / sa.median.max(1.0))
}

fn rows(title: &str, base: &[Timing], new: &[Timing], counts: &mut [usize; 3]) {
    let mut printed = false;
    for b in base {
        let Some(n) = new.iter().find(|n| n.op == b.op) else {
            continue;
        };
        if !printed {
            println!("\n### {title}\n");
            println!("| operation | base ms | new ms | change | p | verdict |");
            println!("|---|---:|---:|---:|---:|---|");
            printed = true;
        }
        let (call, p, rel) = decide(&b.samples_ns, &n.samples_ns);
        counts[call as usize] += 1;
        let (sb, sn) = (summary(&b.samples_ns), summary(&n.samples_ns));
        println!(
            "| {} | {} ± {} | {} ± {} | {:+.1} % | {:.3} | {} |",
            b.op,
            ms(sb.median),
            ms((sb.q3 - sb.q1) / 2.0),
            ms(sn.median),
            ms((sn.q3 - sn.q1) / 2.0),
            rel * 100.0,
            p,
            match call {
                Call::Faster => "**faster**",
                Call::Slower => "**slower**",
                Call::Same => "same",
            }
        );
    }
}

pub fn run(base: &Path, new: &Path) -> Result<(), String> {
    let (a, b) = (load(base)?, load(new)?);
    if a.trace != b.trace {
        return Err(format!("one run traced the engine and the other didn't (base {}, new {}): their times aren't comparable", a.trace, b.trace));
    }
    if a.mode != b.mode {
        return Err(format!("different modes (base {}, new {})", a.mode, b.mode));
    }
    let id = |r: &RunFile| format!("{}{}", &r.repository[..r.repository.len().min(12)], if r.dirty { "+dirty" } else { "" });
    println!("nuc-bench compare — base {} ({}), new {} ({}), {} / {} repeats, trace {}", id(&a), a.date, id(&b), b.date, a.reps, b.reps, a.trace);
    if a.machine != b.machine {
        println!("WARNING: different machines ({} / {})", a.machine, b.machine);
    }
    if a.lock_seen || b.lock_seen {
        println!("WARNING: a run started while the measurement lock existed");
    }

    // Correctness first.
    let mut changes = Vec::new();
    for o in &b.scenarios {
        let before = a.scenarios.iter().find(|x| x.name == o.name).map(|x| x.correctness.verdict());
        let now = o.correctness.verdict();
        if before != Some(now) {
            changes.push(format!("- {}: {:?} → {:?}", o.name, before, now));
        }
    }
    if !changes.is_empty() {
        println!("\n## Correctness changed\n\n{}", changes.join("\n"));
    }

    println!("\n## Speed");
    let mut counts = [0usize; 3];
    for o in b.scenarios.iter().filter(|o| individual(o)) {
        if let Some(x) = a.scenarios.iter().find(|x| x.name == o.name) {
            rows(&o.name, &x.timings, &o.timings, &mut counts);
        }
    }
    for group in ["chrome", "m1", "tailwind"] {
        // Only scenarios both runs have, so the totals add the same things.
        let names: Vec<&str> = b
            .scenarios
            .iter()
            .filter(|o| o.group == group && !individual(o) && o.skipped.is_none())
            .map(|o| o.name.as_str())
            .filter(|n| a.scenarios.iter().any(|x| x.name == *n && x.skipped.is_none()))
            .collect();
        let pick = |r: &RunFile| -> Vec<Timing> {
            let list: Vec<&Outcome> = r.scenarios.iter().filter(|o| names.contains(&o.name.as_str())).collect();
            group_samples(&list)
        };
        if !names.is_empty() {
            rows(&format!("{group}: {} scenarios added up", names.len()), &pick(&a), &pick(&b), &mut counts);
        }
    }
    println!("\n{} faster, {} slower, {} same (p < {P} and beyond both runs' spread)", counts[0], counts[1], counts[2]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_is_the_same() {
        let a: Vec<u64> = (0..21).map(|i| 1_000_000 + (i * 37 % 21) * 1000).collect();
        let b: Vec<u64> = (0..21).map(|i| 1_000_000 + (i * 11 % 21) * 1000).collect();
        assert_eq!(decide(&a, &b).0, Call::Same);
    }

    #[test]
    fn a_clear_shift_is_called() {
        let a: Vec<u64> = (0..21).map(|i| 1_000_000 + (i % 7) * 1000).collect();
        let b: Vec<u64> = a.iter().map(|x| x + 200_000).collect();
        assert_eq!(decide(&a, &b).0, Call::Slower);
        assert_eq!(decide(&b, &a).0, Call::Faster);
    }

    #[test]
    fn a_shift_inside_the_spread_is_not() {
        // Wide spread (±30 %), medians 5 % apart.
        let a: Vec<u64> = (0..21).map(|i| 700_000 + i * 30_000).collect();
        let b: Vec<u64> = a.iter().map(|x| x + 50_000).collect();
        assert_eq!(decide(&a, &b).0, Call::Same);
    }
}

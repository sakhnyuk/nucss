//! The engine's phases and counters (`nucss-engine/src/trace.rs`), when this bench is built
//! with `--features trace`; without it, none (and the engine has no trace code at all).

use serde::{Deserialize, Serialize};

pub const ENABLED: bool = cfg!(feature = "trace");

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Phase {
    pub name: String,
    pub calls: u64,
    /// Own time, phases entered inside it excluded.
    pub self_ns: u64,
    /// Its outermost entries' time, phases inside included.
    pub inclusive_ns: u64,
    /// Own time per kind of node.
    pub by_kind: Vec<(String, u64)>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct PerNode {
    pub name: String,
    pub nodes: u64,
    pub events: u64,
    pub max: u32,
    pub p50: u32,
    pub p90: u32,
    pub p99: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Trace {
    pub phases: Vec<Phase>,
    pub counters: Vec<(String, u64)>,
    pub per_node: Vec<PerNode>,
}

impl Trace {
    pub fn counter(&self, name: &str) -> u64 {
        self.counters.iter().find(|(n, _)| n == name).map_or(0, |(_, v)| *v)
    }
}

/// What one traced span costs now (ns), when tracing is on.
pub fn span_cost_ns() -> Option<f64> {
    #[cfg(feature = "trace")]
    {
        Some(nucss_engine::trace::calibrate())
    }
    #[cfg(not(feature = "trace"))]
    {
        None
    }
}

/// Forgets what was recorded so far.
pub fn reset() {
    #[cfg(feature = "trace")]
    {
        let _ = nucss_engine::trace::take();
    }
}

/// What was recorded since the last `reset` / `take`.
pub fn take() -> Option<Trace> {
    #[cfg(feature = "trace")]
    {
        use nucss_engine::trace as t;
        let r = t::take();
        Some(Trace {
            phases: r
                .phases
                .iter()
                .map(|p| Phase {
                    name: p.phase.name().to_owned(),
                    calls: p.calls,
                    self_ns: p.self_ns,
                    inclusive_ns: p.inclusive_ns,
                    by_kind: p.by_kind.iter().map(|(k, ns)| (k.name().to_owned(), *ns)).collect(),
                })
                .collect(),
            counters: r.counters.iter().map(|(c, n)| (c.name().to_owned(), *n)).collect(),
            per_node: r
                .per_node
                .iter()
                .filter(|(_, d)| d.nodes > 0)
                .map(|(t, d)| PerNode {
                    name: t.name().to_owned(),
                    nodes: d.nodes,
                    events: d.events,
                    max: d.max,
                    p50: d.p50,
                    p90: d.p90,
                    p99: d.p99,
                })
                .collect(),
        })
    }
    #[cfg(not(feature = "trace"))]
    {
        None
    }
}

/// Phases and counters added up (several scenarios' medians in one row).
pub fn add(into: &mut Trace, t: &Trace) {
    for p in &t.phases {
        match into.phases.iter_mut().find(|q| q.name == p.name) {
            Some(q) => {
                q.calls += p.calls;
                q.self_ns += p.self_ns;
                q.inclusive_ns += p.inclusive_ns;
                for (k, ns) in &p.by_kind {
                    match q.by_kind.iter_mut().find(|(j, _)| j == k) {
                        Some((_, v)) => *v += ns,
                        None => q.by_kind.push((k.clone(), *ns)),
                    }
                }
            }
            None => into.phases.push(p.clone()),
        }
    }
    for (c, n) in &t.counters {
        match into.counters.iter_mut().find(|(d, _)| d == c) {
            Some((_, v)) => *v += n,
            None => into.counters.push((c.clone(), *n)),
        }
    }
    for d in &t.per_node {
        match into.per_node.iter_mut().find(|e| e.name == d.name) {
            Some(e) => {
                e.nodes += d.nodes;
                e.events += d.events;
                e.max = e.max.max(d.max);
                // Percentiles don't add: the largest of the parts is shown.
                e.p50 = e.p50.max(d.p50);
                e.p90 = e.p90.max(d.p90);
                e.p99 = e.p99.max(d.p99);
            }
            None => into.per_node.push(d.clone()),
        }
    }
}

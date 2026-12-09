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

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct PerNode {
    pub name: String,
    pub nodes: u64,
    pub events: u64,
    pub max: u32,
    pub p50: u32,
    pub p90: u32,
    pub p99: u32,
    /// Per-scenario `(nodes, p50, p90, p99)` samples accumulated during `trace::add` so
    /// group rows report node-weighted quantiles of scenario quantiles rather than the
    /// single worst scenario's quantile.
    #[serde(skip)]
    samples: Vec<(u64, u32, u32, u32)>,
}

impl PartialEq for PerNode {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.nodes == other.nodes
            && self.events == other.events
            && self.max == other.max
            && self.p50 == other.p50
            && self.p90 == other.p90
            && self.p99 == other.p99
    }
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
                    samples: Vec::new(),
                })
                .collect(),
        })
    }
    #[cfg(not(feature = "trace"))]
    {
        None
    }
}

/// Node-weighted quantile of per-scenario quantiles. Because `PerNode` only carries per-scenario
/// summary quantiles (not raw per-node histograms), aggregating a group computes the nearest-rank
/// `num/den` quantile over scenario quantiles weighted by each scenario's `nodes`.
fn weighted_quantile(
    samples: &[(u64, u32, u32, u32)],
    total_nodes: u64,
    extract: fn(&(u64, u32, u32, u32)) -> u32,
    num: u64,
    den: u64,
) -> u32 {
    if samples.is_empty() || total_nodes == 0 {
        return 0;
    }
    let mut pairs: Vec<(u32, u64)> = samples.iter().map(|s| (extract(s), s.0)).collect();
    pairs.sort_unstable_by_key(|&(v, _)| v);
    let target = (total_nodes.saturating_mul(num)).div_ceil(den).max(1);
    let mut acc = 0u64;
    for (v, w) in &pairs {
        acc += *w;
        if acc >= target {
            return *v;
        }
    }
    pairs.last().map_or(0, |&(v, _)| v)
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
                if e.samples.is_empty() && e.nodes > 0 {
                    e.samples.push((e.nodes, e.p50, e.p90, e.p99));
                }
                if !d.samples.is_empty() {
                    e.samples.extend_from_slice(&d.samples);
                } else if d.nodes > 0 {
                    e.samples.push((d.nodes, d.p50, d.p90, d.p99));
                }
                e.nodes += d.nodes;
                e.events += d.events;
                e.max = e.max.max(d.max);
                // Weighted quantile of per-scenario quantiles (exact per-node samples are not stored).
                e.p50 = weighted_quantile(&e.samples, e.nodes, |s| s.1, 50, 100);
                e.p90 = weighted_quantile(&e.samples, e.nodes, |s| s.2, 90, 100);
                e.p99 = weighted_quantile(&e.samples, e.nodes, |s| s.3, 99, 100);
            }
            None => into.per_node.push(d.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scenario(nodes: u64, events: u64, max: u32, p50: u32, p90: u32, p99: u32) -> Trace {
        Trace {
            phases: Vec::new(),
            counters: Vec::new(),
            per_node: vec![PerNode {
                name: "flex".into(),
                nodes,
                events,
                max,
                p50,
                p90,
                p99,
                samples: Vec::new(),
            }],
        }
    }

    #[test]
    fn weighted_quantiles_resist_single_outlier_and_preserve_max() {
        let mut agg = Trace::default();
        for _ in 0..300 {
            add(&mut agg, &scenario(2, 2, 1, 1, 1, 1));
        }
        add(&mut agg, &scenario(2, 8, 4, 4, 4, 4));
        let e = &agg.per_node[0];
        assert_eq!(e.nodes, 602);
        assert_eq!(e.events, 608);
        assert_eq!(e.max, 4);
        assert_eq!(e.p50, 1);
        assert_eq!(e.p90, 1);
        assert_eq!(e.p99, 1);
    }

    #[test]
    fn aggregation_is_order_independent_and_roundtrips_json() {
        let items = [
            scenario(10, 10, 2, 1, 1, 2),
            scenario(80, 160, 5, 2, 3, 4),
            scenario(10, 40, 8, 4, 6, 8),
        ];
        let mut forward = Trace::default();
        for s in &items {
            add(&mut forward, s);
        }
        let mut reverse = Trace::default();
        for s in items.iter().rev() {
            add(&mut reverse, s);
        }
        assert_eq!(forward, reverse);
        let e = &forward.per_node[0];
        assert_eq!(e.nodes, 100);
        assert_eq!(e.max, 8);
        assert_eq!(e.p50, 2);
        assert_eq!(e.p90, 3);
        assert_eq!(e.p99, 8);

        let json = serde_json::to_string(&forward).expect("serialize");
        assert!(!json.contains("samples"));
        let decoded: Trace = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(decoded, forward);
    }
}

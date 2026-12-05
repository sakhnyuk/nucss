//! `nuc-bench explain <scenario> <label>`: every layout call and measurement of one node's subtree in
//! a scenario's first layout, in order, as a call tree. It shows where each algorithm run and each
//! measurement comes from (docs/internals/TAFFY-PERF.md). Needs the engine's trace (`--features trace`).

#[cfg(feature = "trace")]
pub fn run(sc: &crate::fixture::Scenario, label: &str) -> Result<String, String> {
    use std::fmt::Write;

    use nucss_engine::trace::{self, Answer, Event};
    use taffy::{AvailableSpace, LayoutInput, RunMode, Size};

    use crate::fixture::{self, Op};
    use crate::replay::Replay;

    let node_id = sc
        .checks
        .iter()
        .flatten()
        .find(|c| c.label == label)
        .map(|c| c.node)
        .ok_or_else(|| format!("{}: no node labelled {label}", sc.name))?;
    let labels: std::collections::HashMap<u32, &str> = sc
        .checks
        .iter()
        .flatten()
        .map(|c| (c.node, c.label.as_str()))
        .collect();
    let ops = fixture::decode_all(&sc.ops)?;
    let mut replay = Replay::new(&sc.sheets)?;
    let first_solve = ops
        .iter()
        .position(|o| matches!(o, Op::Solve(..)))
        .ok_or("the scenario never solves")?;
    for op in &ops[..first_solve] {
        replay.run(op);
    }
    trace::log_start();
    replay.run(&ops[first_solve]);
    let events = trace::log_take();
    // SAFETY: a live node of this replay, on this thread.
    let subtree = unsafe { trace::subtree(replay.node(node_id)) };
    let name = |addr: usize| -> String {
        replay
            .live()
            .find(|&(_, p)| p as usize == addr)
            .map(|(id, _)| {
                labels
                    .get(&id)
                    .map_or(format!("#{id}"), |l| (*l).to_owned())
            })
            .unwrap_or_else(|| format!("{addr:#x}"))
    };
    let opt = |v: Option<f32>| v.map_or("-".to_owned(), |v| format!("{v}"));
    let space = |a: AvailableSpace| match a {
        AvailableSpace::Definite(v) => format!("{v}"),
        AvailableSpace::MinContent => "min".into(),
        AvailableSpace::MaxContent => "max".into(),
    };
    let input = |i: &LayoutInput| {
        format!(
            "{} {:?} {:?} known {}×{} avail {}×{} parent {}×{}",
            match i.run_mode {
                RunMode::PerformLayout => "LAYOUT",
                RunMode::ComputeSize => "size",
                RunMode::PerformHiddenLayout => "hidden",
            },
            i.axis,
            i.sizing_mode,
            opt(i.known_dimensions.width),
            opt(i.known_dimensions.height),
            space(i.available_space.width),
            space(i.available_space.height),
            opt(i.parent_size.width),
            opt(i.parent_size.height),
        )
    };
    let size = |s: Size<f32>| format!("{}×{}", s.width, s.height);
    let mode = |m: i32| match m {
        0 => "undefined",
        1 => "exactly",
        2 => "at-most",
        _ => "?",
    };
    let inside: std::collections::HashSet<usize> = subtree.into_iter().collect();
    let mut out = String::new();
    let _ = writeln!(out, "{} — first layout, the subtree of {label}:", sc.name);
    let mut depth = 0usize;
    let mut base: Option<usize> = None;
    for e in &events {
        match *e {
            Event::Enter {
                node,
                asked,
                fitted,
            } => {
                if inside.contains(&node) {
                    let d = depth - *base.get_or_insert(depth);
                    let fit = if fitted == asked {
                        String::new()
                    } else {
                        format!("  → fitted: {}", input(&fitted))
                    };
                    let _ = writeln!(
                        out,
                        "{:w$}{} {}{fit}",
                        "",
                        name(node),
                        input(&asked),
                        w = d * 2
                    );
                }
                depth += 1;
            }
            Event::Leave {
                node,
                answer,
                size: s,
            } => {
                depth -= 1;
                if inside.contains(&node) {
                    let d = depth - base.unwrap_or(depth);
                    let how = match answer {
                        Answer::Cache => "cache".to_owned(),
                        Answer::Bounded => "bounded (Yoga's rule)".to_owned(),
                        Answer::Ran(p) => p.name().to_owned(),
                    };
                    let _ = writeln!(out, "{:w$}= {} {how}", "", size(s), w = d * 2 + 2);
                }
            }
            Event::Measure {
                node,
                width,
                width_mode,
                height,
                height_mode,
                size: (mw, mh),
                reused,
            } => {
                if inside.contains(&node) {
                    let d = depth - base.unwrap_or(depth);
                    let _ = writeln!(
                        out,
                        "{:w$}measure {} {width} × {} {height} → {mw}×{mh}{}",
                        "",
                        mode(width_mode),
                        mode(height_mode),
                        if reused { " (reused)" } else { " (callback)" },
                        w = d * 2 + 2
                    );
                }
            }
            Event::MinContent { node, width } => {
                if inside.contains(&node) {
                    let d = depth - base.unwrap_or(depth);
                    let _ = writeln!(out, "{:w$}min-content width {width}", "", w = d * 2 + 2);
                }
            }
        }
    }
    replay.destroy_all();
    Ok(out)
}

#[cfg(not(feature = "trace"))]
pub fn run(_: &crate::fixture::Scenario, _: &str) -> Result<String, String> {
    Err("explain needs the engine's trace: a build with --features trace (scripts/nuc-bench explain)".into())
}

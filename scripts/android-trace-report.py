#!/usr/bin/env python3
"""Where the time of the bench's steps goes in a Perfetto trace of the example app (scripts/android-profile.sh).

    .tools/venv/bin/python scripts/android-trace-report.py <trace.pftrace> [--step "mount "] [--top 30]

Needs the venv's `perfetto`, `pandas` and `numpy` and `.tools/perfetto/trace_processor_shell` (Perfetto's release).

For every window of the app's main thread named `nuc-bench <step><case>` (BenchScreen's sections, through the probe):
its length; the main thread's state in it (running on a CPU, runnable but waiting for one, sleeping or blocked); the
self time of every trace section inside it, by name (a section's time minus its child sections': the painter's
`nucss paint`, the engine's phases in a trace build, the platform's `measure` / `layout` / `Choreographer`, ART's
`GC` and lock waits); and the time ART's garbage collector ran on its own threads during the window. Medians over the
windows, ms. Time in no section is "(no section)": React, Hermes, NitroUI's own code and everything not traced.
"""
import argparse
import os
import statistics
import sys
from collections import defaultdict

from perfetto.trace_processor import TraceProcessor, TraceProcessorConfig



def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("trace")
    ap.add_argument("--step", default="mount ", help="the step's name prefix after 'nuc-bench ' (default: mount)")
    ap.add_argument("--top", type=int, default=30)
    args = ap.parse_args()
    # The trace processor binary lives in the project's tools (.tools/perfetto), not in a download cache.
    shell = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".tools", "perfetto", "trace_processor_shell")
    config = TraceProcessorConfig(bin_path=shell) if os.path.exists(shell) else None
    tp = TraceProcessor(trace=args.trace, config=config) if config else TraceProcessor(trace=args.trace)

    # The app's main thread is the one with the bench's step sections (a process scanned before it was renamed after
    # its fork is listed as "<pre-initialized>", so its name can't be relied on).
    found = tp.query(
        """
        select t.utid, t.tid, t.upid from slice s join thread_track tt on s.track_id = tt.id join thread t using (utid)
        where s.name like 'nuc-bench %' limit 1
        """
    ).as_pandas_dataframe()
    if found.empty:
        sys.exit("no 'nuc-bench …' sections in the trace (an app without the probe's marks, or the app didn't run?)")
    main_utid, pid, upid = int(found.utid[0]), int(found.tid[0]), int(found.upid[0])
    slices = tp.query(
        f"""
        select s.id, s.ts, s.dur, s.name, s.depth, s.parent_id
        from slice s join thread_track t on s.track_id = t.id
        where t.utid = {main_utid}
        order by s.ts
        """
    ).as_pandas_dataframe()
    # Self time of every slice: its duration minus its direct children's.
    child_time = slices[slices.parent_id.notna()].groupby("parent_id").dur.sum()
    slices["self"] = slices.dur - slices.id.map(child_time).fillna(0)
    prefix = f"nuc-bench {args.step}"
    windows = slices[slices.name.str.startswith(prefix, na=False)]
    if windows.empty:
        sys.exit(f"no '{prefix}…' sections on the main thread (an app without the probe's marks?)")

    gc_threads = tp.query(
        f"select utid, name from thread where upid = {upid} and (name like 'HeapTaskDaemon%' or name like '%GC%')"
    ).as_pandas_dataframe()
    gc_utids = ",".join(str(u) for u in gc_threads.utid) or "-1"

    per_window = []
    for w in windows.itertuples():
        start, end = w.ts, w.ts + w.dur
        inside = slices[(slices.ts >= start) & (slices.ts + slices.dur <= end) & (slices.id != w.id)]
        by_name: dict[str, float] = defaultdict(float)
        for s in inside.itertuples():
            by_name[s.name] += s.self
        by_name["(no section)"] = w.self
        states = tp.query(
            f"""
            select state, sum(min(ts + dur, {end}) - max(ts, {start})) as t
            from thread_state where utid = {main_utid} and ts < {end} and ts + dur > {start}
            group by state
            """
        ).as_pandas_dataframe()
        gc = tp.query(
            f"""
            select sum(min(ts + dur, {end}) - max(ts, {start})) as t
            from thread_state where utid in ({gc_utids}) and state = 'Running' and ts < {end} and ts + dur > {start}
            """
        ).as_pandas_dataframe()
        per_window.append(
            {
                "name": w.name,
                "dur": w.dur,
                "sections": by_name,
                "states": dict(zip(states.state, states.t)),
                "gc": float(gc.t[0] or 0),
            }
        )

    ms = lambda ns: ns / 1e6
    med = lambda xs: statistics.median(xs) if xs else 0.0
    names = sorted({w["name"] for w in per_window})
    print(f"trace {args.trace}: {len(per_window)} windows ({', '.join(names)}), pid {pid}")
    print(f"window length: median {ms(med([w['dur'] for w in per_window])):.1f} ms, "
          f"all {', '.join(f'{ms(w['dur']):.0f}' for w in per_window)}")
    print("\nmain thread state (median ms):")
    for state in sorted({s for w in per_window for s in w["states"]}):
        print(f"  {state:<12} {ms(med([w['states'].get(state, 0) for w in per_window])):8.1f}")
    print(f"\nGC threads running during the window (median ms): {ms(med([w['gc'] for w in per_window])):.1f}")
    print(f"\nself time by section (median ms over windows, top {args.top}):")
    totals = defaultdict(list)
    for w in per_window:
        for n in {n for x in per_window for n in x["sections"]}:
            totals[n].append(w["sections"].get(n, 0.0))
    rows = sorted(((med(v), n) for n, v in totals.items()), reverse=True)[: args.top]
    for t, n in rows:
        print(f"  {ms(t):8.2f}  {n}")
    samples_report(tp, main_utid, per_window, windows, med, args.top)

    counts = defaultdict(list)
    for w in windows.itertuples():
        inside = slices[(slices.ts >= w.ts) & (slices.ts + slices.dur <= w.ts + w.dur)]
        c = inside.name.value_counts()
        for n, k in c.items():
            counts[n].append(k)
    print("\nsections per window (median count, top 15):")
    for k, n in sorted(((med(v), n) for n, v in counts.items()), reverse=True)[:15]:
        print(f"  {k:8.0f}  {n}")


# Who a sampled call stack belongs to: the frame nearest the leaf that is nucss's (its Kotlin, its JNI, the
# engine's C entry points), NitroUI's (its Kotlin and C++, Nitro) or Hermes's; with none of them on the stack, the
# platform part the leaf is in. So a text measured by NitroUI's measure function counts as NitroUI's, one measured for
# nucss's min-content as nucss's, and JS interpreted under NitroUI's message loop as Hermes's.
def owner(frames: list[tuple[str, str]]) -> tuple[str, str]:
    """The owner's name and the owning frame's function."""
    for name, mapping in frames:  # leaf first
        if name.startswith("com.margelo.nitro.css."):
            return "nucss Kotlin", name
        if "libNitroUIRuntime.so" in mapping and ("NucJni" in name or "Java_com_margelo_nitro_css" in name):
            return "nucss JNI", name
        if "libNitroUIRuntime.so" in mapping and (name.startswith("NL") or name.startswith("nuc_")):
            return "engine (Rust, from its C entry points)", name
        if name.startswith("com.margelo.nitro.") or "_ZN7margelo5nitro" in name or name.startswith("margelo::nitro"):
            return "NitroUI / Nitro", name
        if "libhermesvm.so" in mapping or "libjsi.so" in mapping:
            return "Hermes / JS", ""
    return platform(frames), ""


def platform(frames: list[tuple[str, str]]) -> str:
    name, mapping = frames[0] if frames else ("", "")
    leaf = name + " " + mapping
    if any(k in leaf for k in ("minikin", "android.text", "libharfbuzz", "android.graphics.Paint", "TextView")):
        return "platform: text"
    if any(k in leaf for k in ("libhwui", "RenderNode", "Canvas", "libskia")):
        return "platform: drawing"
    if any(k in leaf for k in ("android.view", "android.widget", "libandroidfw", "Theme", "Resources")):
        return "platform: views"
    if "libart" in mapping or "art::" in name or name.startswith("art_"):
        return "ART (runtime, JNI, allocation)"
    if "libc.so" in mapping:
        return "libc (malloc, memcpy)"
    return "other: " + (mapping.rsplit("/", 1)[-1] or "?")


def samples_report(tp, main_utid, per_window, windows, med, top) -> None:
    n = tp.query("select count(*) as n from perf_sample").as_pandas_dataframe().n[0]
    if n == 0:
        return
    callsites = tp.query("select id, parent_id, frame_id from stack_profile_callsite").as_pandas_dataframe()
    frames = tp.query(
        "select f.id, f.name, m.name as mapping from stack_profile_frame f join stack_profile_mapping m on f.mapping = m.id"
    ).as_pandas_dataframe()
    frame = {int(r.id): (r.name or "", r.mapping or "") for r in frames.itertuples()}
    parent = {int(r.id): (None if r.parent_id != r.parent_id or r.parent_id is None else int(r.parent_id), int(r.frame_id)) for r in callsites.itertuples()}
    cache: dict[int, tuple[str, str]] = {}

    def owner_of(callsite: int) -> tuple[str, str]:
        if callsite in cache:
            return cache[callsite]
        chain, c = [], callsite
        while c is not None and c in parent:
            p, f = parent[c]
            chain.append(frame.get(f, ("", "")))
            c = p
        cache[callsite] = owner(chain)
        return cache[callsite]

    rows = tp.query(f"select ts, callsite_id from perf_sample where utid = {main_utid} and callsite_id is not null").as_pandas_dataframe()
    interval = tp.query(f"select ts from perf_sample where utid = {main_utid} order by ts limit 2000").as_pandas_dataframe().ts.diff().median()
    per = []
    functions: dict[tuple[str, str], int] = defaultdict(int)
    for w in windows.itertuples():
        inside = rows[(rows.ts >= w.ts) & (rows.ts < w.ts + w.dur)]
        counts: dict[str, int] = defaultdict(int)
        for c in inside.callsite_id:
            who, function = owner_of(int(c))
            counts[who] += 1
            if function:
                functions[(who, function)] += 1
        per.append(counts)
    print(f"\nmain thread samples by owner (summed over the {len(per)} windows; one sample ≈ {interval / 1e6:.2f} ms):")
    names = {k for c in per for k in c}
    sums = sorted(((sum(c.get(k, 0) for c in per), k) for k in names), reverse=True)[:top]
    total = sum(sum(c.values()) for c in per)
    for k, name in sums:
        print(f"  {k:6d}  {100 * k / max(total, 1):5.1f} %  {name}")
    running = sum(w["states"].get("Running", 0) for w in per_window)
    print(f"  {total:6d}  samples in the windows; the main thread ran {running / 1e6:.0f} ms in them")
    print("\nthe owning functions (nucss's and NitroUI's, top 25):")
    for (who, function), k in sorted(functions.items(), key=lambda x: -x[1])[:25]:
        print(f"  {k:6d}  {who:<28.28}  {function[:110]}")


if __name__ == "__main__":
    main()

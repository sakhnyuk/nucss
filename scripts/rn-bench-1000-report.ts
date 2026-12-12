#!/usr/bin/env bun
// Aggregates 1000-card React Native Fabric benchmark runs (@nucss/rn, @nucss/rn-lite,
// stock StyleSheet) and optional NitroUI bench reference JSON into Markdown and JSON reports.
//
// Usage:
//   bun scripts/rn-bench-1000-report.ts <run1.json> [run2.json ...] \
//     [--nitro-ref <nuc-bench-app.json>] \
//     [--gfxinfo <target>=<framestats.txt>]... \
//     [--meta <key>=<value>]... \
//     [--markdown <out.md>] [--json <out.json>]

import { readFileSync, writeFileSync } from 'node:fs';
import { parseArgs } from 'node:util';
import {
  median,
  percentile,
  quantile,
  summarizeMetric,
} from '../apps/rn-bench-shared/bench1000Stats';
import {
  BENCH_1000_STEPS,
  bench1000ExpectedElements,
} from '../apps/rn-bench-shared/bench1000Tokens';
import type {
  Bench1000CaseResult,
  Bench1000CommitSummary,
  Bench1000FrameSummary,
  Bench1000MetricSummary,
  Bench1000RunOutput,
  Bench1000StepName,
} from '../apps/rn-bench-shared/bench1000Types';

export interface NitroRefRow {
  cards: number;
  variant: string;
  label: string;
  steps: Record<string, Bench1000MetricSummary>;
}

export interface WholeRunGfxInfoRow {
  target: string;
  rounds: number;
  frames: Bench1000FrameSummary;
}

export interface AggregatedVariantRow {
  target: string;
  variant: string;
  mode: string;
  label: string;
  cards: number;
  rounds: number;
  expectedElements: number;
  observedNodeCount: number | null;
  ruleCount: number | null;
  firstRunMountJsMs: number;
  firstRunMountWallMs: number;
  steps: Record<
    Bench1000StepName,
    {
      jsCommitMs: Bench1000MetricSummary;
      wallMs: Bench1000MetricSummary;
      roundMedianJsMs: number[];
      roundMedianWallMs: number[];
      commitHook: Bench1000CommitSummary | null;
    }
  >;
  frames: Bench1000FrameSummary;
}

export interface Bench1000SummaryReport {
  format: 1;
  generatedAt: string;
  metadata: Record<string, string>;
  rows: AggregatedVariantRow[];
  wholeRunGfxInfo: WholeRunGfxInfoRow[];
  nitroRef: NitroRefRow[];
}

/**
 * Parses Android `dumpsys gfxinfo <pkg> framestats` output using the same PROFILEDATA
 * columns as scripts/android-frames.sh (`FrameCompleted - IntendedVsync` frame latency).
 */
export function parseAndroidGfxInfo(text: string): Bench1000FrameSummary {
  const totalMatch = /Total frames rendered:\s*(\d+)/.exec(text);
  const jankyMatch = /Janky frames:\s*(\d+)\s*\(([\d.]+)%\)/.exec(text);

  const frameMs: number[] = [];
  const cmdMs: number[] = [];
  let inData = false;
  let cols: Record<string, number> = {};

  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (line === '---PROFILEDATA---') {
      inData = !inData;
      continue;
    }
    if (!inData || line.length === 0) continue;
    const parts = line.split(',').filter((p) => p.length > 0);
    if (parts[0] === 'Flags') {
      cols = {};
      parts.forEach((name, idx) => {
        cols[name] = idx;
      });
      continue;
    }
    if (!('Flags' in cols) || !('IntendedVsync' in cols) || !('FrameCompleted' in cols)) {
      continue;
    }
    const flags = Number(parts[cols.Flags!]);
    if (!Number.isFinite(flags) || (flags & 1) !== 0) continue;
    const iv = Number(parts[cols.IntendedVsync!]);
    const fc = Number(parts[cols.FrameCompleted!]);
    if (Number.isFinite(iv) && Number.isFinite(fc) && iv > 0 && fc >= iv) {
      frameMs.push((fc - iv) / 1e6);
    }
    if ('IssueDrawCommandsStart' in cols && 'SwapBuffers' in cols) {
      const idc = Number(parts[cols.IssueDrawCommandsStart!]);
      const sb = Number(parts[cols.SwapBuffers!]);
      if (Number.isFinite(idc) && Number.isFinite(sb) && idc > 0 && sb >= idc) {
        cmdMs.push((sb - idc) / 1e6);
      }
    }
  }

  const totalFrames = totalMatch ? Number(totalMatch[1]) : frameMs.length;
  const droppedFrames = jankyMatch
    ? Number(jankyMatch[1])
    : frameMs.filter((x) => x > 16.67).length;
  const jankyPct = jankyMatch
    ? Number(jankyMatch[2])
    : totalFrames > 0
      ? (droppedFrames * 100) / totalFrames
      : 0;
  const over16msPct =
    frameMs.length > 0 ? (frameMs.filter((x) => x > 16.67).length * 100) / frameMs.length : 0;

  return {
    source: 'gfxinfo',
    targetFps: 60,
    totalFrames,
    droppedFrames,
    jankyPct,
    frameP50Ms: quantile(frameMs, 0.5),
    frameP90Ms: quantile(frameMs, 0.9),
    frameP95Ms: percentile(frameMs, 95),
    worstFrameMs: frameMs.length > 0 ? Math.max(...frameMs) : 0,
    profiledFrames: frameMs.length,
    over16msPct,
    cmdP50Ms: cmdMs.length > 0 ? quantile(cmdMs, 0.5) : undefined,
    cmdP90Ms: cmdMs.length > 0 ? quantile(cmdMs, 0.9) : undefined,
  };
}

/**
 * Parses either raw `nuc-bench-app.json` (`{ label, results }`) or `app-run.ts` output
 * (`{ scenarios }`) produced by NitroUI `bench/`.
 */
export function parseNitroRefJson(raw: unknown): NitroRefRow[] {
  if (!raw || typeof raw !== 'object') return [];
  const obj = raw as Record<string, unknown>;

  if (Array.isArray(obj.results)) {
    const label = typeof obj.label === 'string' ? obj.label : 'NitroUI bench';
    const rows: NitroRefRow[] = [];
    for (const item of obj.results) {
      if (!item || typeof item !== 'object') continue;
      const r = item as { cards?: number; variant?: string; samples?: Record<string, number[]> };
      if (typeof r.cards !== 'number' || typeof r.variant !== 'string' || !r.samples) continue;
      const steps: Record<string, Bench1000MetricSummary> = {};
      for (const [step, vals] of Object.entries(r.samples)) {
        if (Array.isArray(vals)) {
          steps[step] = summarizeMetric(vals.filter((v) => typeof v === 'number'));
        }
      }
      rows.push({ cards: r.cards, variant: r.variant, label, steps });
    }
    return rows;
  }

  if (Array.isArray(obj.scenarios)) {
    const rows: NitroRefRow[] = [];
    for (const sc of obj.scenarios) {
      if (!sc || typeof sc !== 'object') continue;
      const s = sc as {
        name?: string;
        timings?: { op?: string; samples_ns?: number[] }[];
      };
      if (typeof s.name !== 'string' || !Array.isArray(s.timings)) continue;
      const parts = s.name.split('/');
      const cards = Number(parts[parts.length - 1]);
      if (!Number.isFinite(cards) || cards <= 0) continue;
      const variant = parts.slice(1, -1).join('/') || s.name;
      const steps: Record<string, Bench1000MetricSummary> = {};
      for (const t of s.timings) {
        if (typeof t.op === 'string' && Array.isArray(t.samples_ns)) {
          steps[t.op] = summarizeMetric(t.samples_ns.map((ns) => ns / 1e6));
        }
      }
      rows.push({ cards, variant, label: 'NitroUI bench', steps });
    }
    return rows;
  }

  return [];
}

function mergeCommitSummaries(
  summaries: (Bench1000CommitSummary | null)[],
): Bench1000CommitSummary | null {
  const valid = summaries.filter((s): s is Bench1000CommitSummary => s !== null && s.sampleCount > 0);
  if (valid.length === 0) return null;
  const totalSamples = valid.reduce((a, s) => a + s.sampleCount, 0);
  const p10Vals = valid.map((s) => s.p10Us).filter((v): v is number => typeof v === 'number');
  const p90Vals = valid.map((s) => s.p90Us).filter((v): v is number => typeof v === 'number');
  return {
    sampleCount: totalSamples,
    p50Us: median(valid.map((s) => s.p50Us)),
    p10Us: p10Vals.length === valid.length ? median(p10Vals) : undefined,
    p90Us: p90Vals.length === valid.length ? median(p90Vals) : undefined,
    p95Us: median(valid.map((s) => s.p95Us)),
    maxUs: Math.max(...valid.map((s) => s.maxUs)),
    avgDiffWalkUs:
      valid.reduce((a, s) => a + s.avgDiffWalkUs * s.sampleCount, 0) / totalSamples,
    avgEngineUs:
      valid.reduce((a, s) => a + s.avgEngineUs * s.sampleCount, 0) / totalSamples,
    avgCloneUs:
      valid.reduce((a, s) => a + s.avgCloneUs * s.sampleCount, 0) / totalSamples,
    totalPropsCloned: valid.reduce((a, s) => a + s.totalPropsCloned, 0),
    totalFastPathCloned: valid.reduce((a, s) => a + s.totalFastPathCloned, 0),
  };
}

function mergeFrameSummaries(framesList: Bench1000FrameSummary[]): Bench1000FrameSummary {
  const active = framesList.filter((f) => f.source !== 'none' && f.totalFrames > 0);
  if (active.length === 0) {
    return framesList[0] ?? {
      source: 'none',
      targetFps: 60,
      totalFrames: 0,
      droppedFrames: 0,
      jankyPct: 0,
      frameP50Ms: 0,
      frameP90Ms: 0,
      frameP95Ms: 0,
      worstFrameMs: 0,
    };
  }
  const totalFrames = active.reduce((a, f) => a + f.totalFrames, 0);
  const droppedFrames = active.reduce((a, f) => a + f.droppedFrames, 0);
  return {
    source: active[0]!.source,
    targetFps: active[0]!.targetFps,
    totalFrames,
    droppedFrames,
    jankyPct: totalFrames > 0 ? (droppedFrames / totalFrames) * 100 : 0,
    frameP50Ms: median(active.map((f) => f.frameP50Ms)),
    frameP90Ms: median(active.map((f) => f.frameP90Ms)),
    frameP95Ms: median(active.map((f) => f.frameP95Ms)),
    worstFrameMs: Math.max(...active.map((f) => f.worstFrameMs)),
    profiledFrames:
      active.every((f) => f.profiledFrames !== undefined)
        ? Math.round(median(active.map((f) => f.profiledFrames!)))
        : undefined,
    over16msPct:
      active.every((f) => f.over16msPct !== undefined)
        ? median(active.map((f) => f.over16msPct!))
        : undefined,
    cmdP50Ms:
      active.every((f) => f.cmdP50Ms !== undefined)
        ? median(active.map((f) => f.cmdP50Ms!))
        : undefined,
    cmdP90Ms:
      active.every((f) => f.cmdP90Ms !== undefined)
        ? median(active.map((f) => f.cmdP90Ms!))
        : undefined,
  };
}

const TARGET_SORT_ORDER: Record<string, number> = {
  'rn-full-flex': 0,
  'rn-lite-flex': 1,
  'rn-stock-flex': 2,
  'rn-full-grid': 3,
};

const TARGET_BASE_ORDER: Record<string, number> = {
  'rn-full': 0,
  'rn-lite': 1,
  'rn-stock': 2,
};

export function aggregateBench1000Runs(
  runs: readonly Bench1000RunOutput[],
  options?: {
    gfxInfoByTarget?: Record<string, Bench1000FrameSummary[]>;
    nitroRef?: NitroRefRow[];
    metadata?: Record<string, string>;
  },
): Bench1000SummaryReport {
  const groups = new Map<
    string,
    { target: string; label: string; cases: Bench1000CaseResult[] }
  >();

  for (const run of runs) {
    for (const c of run.results) {
      const key = `${c.cards}::${c.variant}`;
      let entry = groups.get(key);
      if (!entry) {
        entry = { target: run.target, label: run.label, cases: [] };
        groups.set(key, entry);
      }
      entry.cases.push(c);
    }
  }

  const rows: AggregatedVariantRow[] = [];
  for (const { target, label, cases } of groups.values()) {
    const first = cases[0]!;
    const steps = {} as AggregatedVariantRow['steps'];
    for (const stepName of BENCH_1000_STEPS) {
      const allJs: number[] = [];
      const allWall: number[] = [];
      const roundMedianJs: number[] = [];
      const roundMedianWall: number[] = [];
      const commits: (Bench1000CommitSummary | null)[] = [];

      for (const c of cases) {
        const s = c.steps[stepName];
        if (!s) continue;
        allJs.push(...s.jsCommitMs.samples);
        allWall.push(...s.wallMs.samples);
        roundMedianJs.push(s.jsCommitMs.p50);
        roundMedianWall.push(s.wallMs.p50);
        commits.push(s.commitHook);
      }

      steps[stepName] = {
        jsCommitMs: summarizeMetric(allJs),
        wallMs: summarizeMetric(allWall),
        roundMedianJsMs: roundMedianJs,
        roundMedianWallMs: roundMedianWall,
        commitHook: mergeCommitSummaries(commits),
      };
    }

    // Preserve per-case frame monitor metrics (Choreographer on Android, CADisplayLink on iOS).
    // Whole-run Android gfxinfo dumps are reported separately in `wholeRunGfxInfo`.
    const frames = mergeFrameSummaries(cases.map((c) => c.frames));

    const nodeCounts = cases
      .map((c) => c.observedNodeCount)
      .filter((v): v is number => typeof v === 'number');
    const ruleCounts = cases
      .map((c) => c.ruleCount)
      .filter((v): v is number => typeof v === 'number');

    const firstRunJs = cases.map((c) => c.firstRunMountJsMs ?? c.coldMountJsMs ?? 0);
    const firstRunWall = cases.map((c) => c.firstRunMountWallMs ?? c.coldMountWallMs ?? 0);

    rows.push({
      target,
      variant: first.variant,
      mode: first.mode,
      label,
      cards: first.cards,
      rounds: cases.length,
      expectedElements: bench1000ExpectedElements(first.cards),
      observedNodeCount: nodeCounts.length > 0 ? Math.round(median(nodeCounts)) : null,
      ruleCount: ruleCounts.length > 0 ? Math.round(median(ruleCounts)) : null,
      firstRunMountJsMs: median(firstRunJs),
      firstRunMountWallMs: median(firstRunWall),
      steps,
      frames,
    });
  }

  rows.sort((a, b) => {
    if (a.cards !== b.cards) return b.cards - a.cards;
    const oa = TARGET_SORT_ORDER[a.variant] ?? 99;
    const ob = TARGET_SORT_ORDER[b.variant] ?? 99;
    if (oa !== ob) return oa - ob;
    return a.variant.localeCompare(b.variant);
  });

  const wholeRunGfxInfo: WholeRunGfxInfoRow[] = [];
  for (const [target, list] of Object.entries(options?.gfxInfoByTarget ?? {})) {
    if (list.length === 0) continue;
    wholeRunGfxInfo.push({
      target,
      rounds: list.length,
      frames: mergeFrameSummaries(list),
    });
  }
  wholeRunGfxInfo.sort((a, b) => {
    const oa = TARGET_BASE_ORDER[a.target] ?? 99;
    const ob = TARGET_BASE_ORDER[b.target] ?? 99;
    if (oa !== ob) return oa - ob;
    return a.target.localeCompare(b.target);
  });

  return {
    format: 1,
    generatedAt: new Date().toISOString(),
    metadata: options?.metadata ?? {},
    rows,
    wholeRunGfxInfo,
    nitroRef: options?.nitroRef ?? [],
  };
}

function fmtMs(v: number): string {
  return `${v.toFixed(1)} ms`;
}

function fmtRangeMs(m: Bench1000MetricSummary): string {
  return `${m.p50.toFixed(1)} (${m.p10.toFixed(1)}–${m.p90.toFixed(1)}, max ${m.max.toFixed(1)})`;
}

function fmtCommitHookRangeMs(h: Bench1000CommitSummary): string {
  const p50 = (h.p50Us / 1000).toFixed(2);
  const max = (h.maxUs / 1000).toFixed(2);
  if (h.p10Us !== undefined && h.p90Us !== undefined) {
    return `${p50} (${(h.p10Us / 1000).toFixed(2)}–${(h.p90Us / 1000).toFixed(2)}, max ${max}) ms`;
  }
  const p95 = (h.p95Us / 1000).toFixed(2);
  if (p95 === max) {
    return `${p50} (max ${max}) ms`;
  }
  return `${p50} (p95 ${p95}, max ${max}) ms`;
}

function stepLabel(step: Bench1000StepName): string {
  if (step === 'theme flip' || step === 'all cards padding') {
    return `${step} (idiomatic)*`;
  }
  return step;
}

export function renderBench1000Markdown(report: Bench1000SummaryReport): string {
  const lines: string[] = [];
  lines.push('# React Native 1000-Card Benchmark Report');
  lines.push('');

  const metaEntries = Object.entries(report.metadata);
  if (metaEntries.length > 0) {
    for (const [k, v] of metaEntries) {
      lines.push(`- **${k}:** ${v}`);
    }
    lines.push('');
  }

  const cardSizes = Array.from(new Set(report.rows.map((r) => r.cards))).sort((a, b) => b - a);
  for (const cards of cardSizes) {
    const sizeRows = report.rows.filter((r) => r.cards === cards);
    const flexRows = sizeRows.filter((r) => r.mode === 'flex');
    const gridRows = sizeRows.filter((r) => r.mode === 'grid');
    const nitroForSize = report.nitroRef.filter((n) => n.cards === cards);
    const elemCount = sizeRows[0]?.expectedElements ?? bench1000ExpectedElements(cards);

    lines.push(`## ${cards} cards (${elemCount} elements)`);
    lines.push('');

    // 1. Primary flex parity table (wall-time p50 (p10-p90, max) ms)
    const headerCols = [
      ...flexRows.map((r) => `${r.variant} wall (p50, p10–p90, max ms)`),
      ...nitroForSize.map((n) => `NitroUI ${n.variant} (p50, p10–p90, max ms)`),
    ];
    lines.push('### End-to-End Wall Time (`render -> double-rAF`, ms) — Flex Parity');
    lines.push('');
    lines.push(`| Step | ${headerCols.join(' | ')} |`);
    lines.push(`|---|${headerCols.map(() => '---:').join('|')}|`);
    for (const step of BENCH_1000_STEPS) {
      const cells = [
        ...flexRows.map((r) => fmtRangeMs(r.steps[step].wallMs)),
        ...nitroForSize.map((n) => (n.steps[step] ? fmtRangeMs(n.steps[step]!) : '—')),
      ];
      lines.push(`| ${stepLabel(step)} | ${cells.join(' | ')} |`);
    }
    lines.push('');

    // 2. Synchronous JS + Fabric commit table (render -> useLayoutEffect)
    lines.push('### JS + Fabric Commit Time (`render -> useLayoutEffect`, p50, p10–p90, max ms)');
    lines.push('');
    const jsHeaderCols = flexRows.map((r) => `${r.variant} jsCommit`);
    lines.push(`| Step | ${jsHeaderCols.join(' | ')} |`);
    lines.push(`|---|${jsHeaderCols.map(() => '---:').join('|')}|`);
    for (const step of BENCH_1000_STEPS) {
      const cells = flexRows.map((r) => fmtRangeMs(r.steps[step].jsCommitMs));
      lines.push(`| ${stepLabel(step)} | ${cells.join(' | ')} |`);
    }
    lines.push('');

    // 3. C++ CommitHook breakdown (nucss targets only)
    const hookRows = sizeRows.filter((r) =>
      BENCH_1000_STEPS.some((s) => r.steps[s].commitHook !== null),
    );
    if (hookRows.length > 0) {
      lines.push('### Native CommitHook Breakdown (`p50 (p10–p90, max) ms`, avg `walk/engine/clone µs`)');
      lines.push('');
      lines.push(
        '| Variant | Step | CommitHook p50 (p10–p90, max) | Avg walk / eng / clone | FastPath / Cloned (sum over commits) |',
      );
      lines.push('|---|---|---:|---:|---:|');
      for (const r of hookRows) {
        for (const step of BENCH_1000_STEPS) {
          const h = r.steps[step].commitHook;
          if (!h) continue;
          const split = `${h.avgDiffWalkUs.toFixed(0)} / ${h.avgEngineUs.toFixed(0)} / ${h.avgCloneUs.toFixed(0)} µs`;
          lines.push(
            `| ${r.variant} | ${stepLabel(step)} | ${fmtCommitHookRangeMs(h)} | ${split} | ${h.totalFastPathCloned} / ${h.totalPropsCloned} (${h.sampleCount}c) |`,
          );
        }
      }
      lines.push('');
    }

    // 4. Separate optional grid table (never mixed into flex parity)
    if (gridRows.length > 0) {
      lines.push('### Optional CSS Grid Mode (`@nucss/rn` only, separate from flex parity)');
      lines.push('');
      lines.push('| Variant | Step | jsCommit (p50, p10–p90, max ms) | wall (p50, p10–p90, max ms) |');
      lines.push('|---|---|---:|---:|');
      for (const r of gridRows) {
        for (const step of BENCH_1000_STEPS) {
          lines.push(
            `| ${r.variant} | ${stepLabel(step)} | ${fmtRangeMs(r.steps[step].jsCommitMs)} | ${fmtRangeMs(r.steps[step].wallMs)} |`,
          );
        }
      }
      lines.push('');
    }

    // 5. Per-case First-Run Mount, Frame Drops (Choreographer / CADisplayLink) & Engine Metadata
    lines.push('### First-Run Mount, Per-Case Frame Monitor & Engine Metadata');
    lines.push('');
    lines.push(
      '| Variant | Rounds | First-Run Mount (js / wall) | Nodes / Rules | Frame Source | Frames (dropped / jank%) | Frame interval p50 / p90 / worst |',
    );
    lines.push('|---|---:|---:|---:|---|---:|---:|');
    for (const r of sizeRows) {
      const nodesRules = `${r.observedNodeCount ?? '—'} / ${r.ruleCount ?? '—'}`;
      const f = r.frames;
      const frameStats =
        f.source === 'none'
          ? '—'
          : `${f.totalFrames} (${f.droppedFrames} / ${f.jankyPct.toFixed(1)}%)`;
      const frameLatency =
        f.source === 'none'
          ? '—'
          : `${f.frameP50Ms.toFixed(1)} / ${f.frameP90Ms.toFixed(1)} / ${f.worstFrameMs.toFixed(1)} ms`;
      lines.push(
        `| ${r.variant} | ${r.rounds} | ${fmtMs(r.firstRunMountJsMs)} / ${fmtMs(r.firstRunMountWallMs)} | ${nodesRules} | ${f.source} | ${frameStats} | ${frameLatency} |`,
      );
    }
    lines.push('');
  }

  // Dedicated single section for Android whole-run process gfxinfo (never duplicated per card size)
  if (report.wholeRunGfxInfo.length > 0) {
    lines.push('## Whole-Run Process Frame Stats (`dumpsys gfxinfo framestats`, Android)');
    lines.push('');
    lines.push(
      'Whole-run process gfxinfo (startup + all cases). `Total / Janky (whole run)` are cumulative process counters; latency percentiles and `>16.7ms%` come from the `PROFILEDATA` ring buffer (`last N frames`, typically 120) using `FrameCompleted - IntendedVsync`.',
    );
    lines.push('');
    lines.push(
      '| Target | Rounds | Total / Janky (whole run) | Window | >16.7ms% (last N) | Frame latency p50 / p90 / worst (last N) | Cmd p50 / p90 (last N) |',
    );
    lines.push('|---|---:|---:|---:|---:|---:|---:|');
    for (const row of report.wholeRunGfxInfo) {
      const f = row.frames;
      const winLabel = f.profiledFrames !== undefined ? `last ${f.profiledFrames}f` : '—';
      const over16 = f.over16msPct !== undefined ? `${f.over16msPct.toFixed(1)}%` : '—';
      const cmd =
        f.cmdP50Ms !== undefined && f.cmdP90Ms !== undefined
          ? `${f.cmdP50Ms.toFixed(1)} / ${f.cmdP90Ms.toFixed(1)} ms`
          : '—';
      lines.push(
        `| ${row.target} | ${row.rounds} | ${f.totalFrames} / ${f.droppedFrames} (${f.jankyPct.toFixed(1)}%) | ${winLabel} | ${over16} | ${f.frameP50Ms.toFixed(1)} / ${f.frameP90Ms.toFixed(1)} / ${f.worstFrameMs.toFixed(1)} ms | ${cmd} |`,
      );
    }
    lines.push('');
  }

  lines.push('## Methodology Notes');
  lines.push('');
  lines.push(
    '- **`*all cards padding (idiomatic)`** compares each target\'s idiomatic bulk-style update (non-equivalent work, matching NitroUI `classes` vs `props`): `@nucss/rn` and `@nucss/rn-lite` toggle one class on the list (`.b1k-list-padded { --b1k-pad: 20px }`) so CSS variables cascade natively, whereas `rn-stock` re-renders and swaps the `StyleSheet` object on every card.',
  );
  lines.push(
    '- **`*theme flip (idiomatic)`** compares each target\'s idiomatic theming path (non-equivalent work): for `@nucss/rn` and `@nucss/rn-lite`, `jsCommit` times synchronous `documentElement.setAttribute(\'data-theme\', ...)` and `wall` measures `setAttribute -> presented frame` (native root cascade without a React re-render), whereas `rn-stock` measures React `StyleSheet.create` palette re-render (`render -> double-rAF`). NitroUI\'s 1000-card `BenchScreen` has no `theme flip` step (shown as `—` in NitroUI columns).',
  );
  lines.push(
    '- **`wallMs` VSync resolution:** `render -> double-rAF` is quantized to the display refresh period (~16.7 ms at 60 Hz on iOS Simulator / 60 Hz panels, ~8.3 ms at 120 Hz ProMotion).',
  );
  lines.push(
    '- **`getMetrics()` / `resetMetrics()`:** invoked only during the 30 ms inter-step settle window on `@nucss/rn` and `@nucss/rn-lite` (`rn-stock` has no native runtime hook).',
  );
  lines.push(
    '- **`First-Run Mount`:** iteration `#0` of each case. Only the first case executed after process launch is a true cold mount; subsequent cases (e.g., `1000` after `200`, or `grid` after `flex`) run in a warmed process.',
  );
  lines.push('');

  return lines.join('\n');
}

function main(): void {
  const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: {
      'nitro-ref': { type: 'string', multiple: true },
      gfxinfo: { type: 'string', multiple: true },
      meta: { type: 'string', multiple: true },
      markdown: { type: 'string' },
      json: { type: 'string' },
    },
  });

  if (positionals.length === 0) {
    console.error(
      'usage: bun scripts/rn-bench-1000-report.ts <run1.json> [run2.json ...] [--nitro-ref file] [--gfxinfo target=file] [--meta k=v] [--markdown out.md] [--json out.json]',
    );
    process.exit(2);
  }

  const runs: Bench1000RunOutput[] = positionals.map(
    (path) => JSON.parse(readFileSync(path, 'utf8')) as Bench1000RunOutput,
  );

  const nitroRef: NitroRefRow[] = [];
  for (const refPath of values['nitro-ref'] ?? []) {
    const parsed = JSON.parse(readFileSync(refPath, 'utf8'));
    nitroRef.push(...parseNitroRefJson(parsed));
  }

  const gfxInfoByTarget: Record<string, Bench1000FrameSummary[]> = {};
  for (const entry of values.gfxinfo ?? []) {
    const eq = entry.indexOf('=');
    if (eq <= 0) continue;
    const target = entry.slice(0, eq);
    const filePath = entry.slice(eq + 1);
    const summary = parseAndroidGfxInfo(readFileSync(filePath, 'utf8'));
    if (!gfxInfoByTarget[target]) gfxInfoByTarget[target] = [];
    gfxInfoByTarget[target]!.push(summary);
  }

  const metadata: Record<string, string> = {};
  for (const entry of values.meta ?? []) {
    const eq = entry.indexOf('=');
    if (eq <= 0) continue;
    metadata[entry.slice(0, eq)] = entry.slice(eq + 1);
  }

  const report = aggregateBench1000Runs(runs, { gfxInfoByTarget, nitroRef, metadata });
  const md = renderBench1000Markdown(report);

  if (values.json) {
    writeFileSync(values.json, `${JSON.stringify(report, null, 2)}\n`, 'utf8');
  }
  if (values.markdown) {
    writeFileSync(values.markdown, `${md}\n`, 'utf8');
  }
  console.log(md);
}

if (import.meta.main) {
  main();
}

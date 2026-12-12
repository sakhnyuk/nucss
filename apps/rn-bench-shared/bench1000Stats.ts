// Pure statistical helpers for the 1000-card benchmark.

import type {
  Bench1000CommitSample,
  Bench1000CommitSummary,
  Bench1000FrameSummary,
  Bench1000MetricSummary,
} from './bench1000Types';

/**
 * Quantile using nearest-rank interpolation matching conformance/bench/app-run.ts (`q(xs, p)`).
 */
export function quantile(values: readonly number[], p: number): number {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  const clamped = Math.max(0, Math.min(1, p));
  const idx = Math.min(sorted.length - 1, Math.round((sorted.length - 1) * clamped));
  return sorted[idx] ?? 0;
}

/**
 * Median matching bench/src/bench/BenchScreen.tsx (`sorted[Math.floor(len / 2)]`).
 */
export function median(values: readonly number[]): number {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)] ?? 0;
}

/**
 * Upper-tail percentile using ceil-index matching apps/rn-full-bench/src/benchDiagnostics.ts.
 */
export function percentile(values: readonly number[], p: number): number {
  if (values.length === 0) return 0;
  const sorted = [...values].sort((a, b) => a - b);
  const idx = Math.min(sorted.length - 1, Math.max(0, Math.ceil((p / 100) * sorted.length) - 1));
  return sorted[idx] ?? 0;
}

export function summarizeMetric(samples: readonly number[]): Bench1000MetricSummary {
  const copy = [...samples];
  return {
    p50: median(copy),
    p95: percentile(copy, 95),
    max: copy.length > 0 ? Math.max(...copy) : 0,
    p10: quantile(copy, 0.1),
    p90: quantile(copy, 0.9),
    samples: copy,
  };
}

export function summarizeCommitSamples(
  commits: readonly Bench1000CommitSample[],
): Bench1000CommitSummary | null {
  if (commits.length === 0) return null;
  const totals = commits.map((c) => c.totalUs);
  const sumWalk = commits.reduce((acc, c) => acc + c.diffWalkUs, 0);
  const sumEngine = commits.reduce((acc, c) => acc + c.engineUs, 0);
  const sumClone = commits.reduce((acc, c) => acc + c.cloneUs, 0);
  return {
    sampleCount: commits.length,
    p50Us: median(totals),
    p10Us: quantile(totals, 0.1),
    p90Us: quantile(totals, 0.9),
    p95Us: percentile(totals, 95),
    maxUs: Math.max(...totals),
    avgDiffWalkUs: sumWalk / commits.length,
    avgEngineUs: sumEngine / commits.length,
    avgCloneUs: sumClone / commits.length,
    totalPropsCloned: commits.reduce((acc, c) => acc + c.propsCloned, 0),
    totalFastPathCloned: commits.reduce((acc, c) => acc + c.fastPathCloned, 0),
  };
}

export function emptyFrameSummary(): Bench1000FrameSummary {
  return {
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

export function normalizeFrameSummary(
  raw: Partial<Bench1000FrameSummary> | null | undefined,
): Bench1000FrameSummary {
  if (!raw) return emptyFrameSummary();
  const totalFrames = Number.isFinite(raw.totalFrames) ? Math.max(0, raw.totalFrames!) : 0;
  const droppedFrames = Number.isFinite(raw.droppedFrames) ? Math.max(0, raw.droppedFrames!) : 0;
  const jankyPct = Number.isFinite(raw.jankyPct)
    ? raw.jankyPct!
    : totalFrames > 0
      ? (droppedFrames * 100) / totalFrames
      : 0;
  return {
    source: raw.source ?? 'none',
    targetFps: Number.isFinite(raw.targetFps) && raw.targetFps! > 0 ? raw.targetFps! : 60,
    totalFrames,
    droppedFrames,
    jankyPct,
    frameP50Ms: Number.isFinite(raw.frameP50Ms) ? raw.frameP50Ms! : 0,
    frameP90Ms: Number.isFinite(raw.frameP90Ms) ? raw.frameP90Ms! : 0,
    frameP95Ms: Number.isFinite(raw.frameP95Ms) ? raw.frameP95Ms! : 0,
    worstFrameMs: Number.isFinite(raw.worstFrameMs) ? raw.worstFrameMs! : 0,
    over16msPct: raw.over16msPct,
    cmdP50Ms: raw.cmdP50Ms,
    cmdP90Ms: raw.cmdP90Ms,
  };
}

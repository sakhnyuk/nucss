// React Native Fabric runtime smoke shared by apps/rn-full-bench and apps/rn-lite-bench.
// Pure TypeScript (no JSX): each app renders its own trees under its own JSX runtime and hands the
// cases a context; this file runs them, records checks and structural counters, and writes the JSON
// that scripts/ci/rn-smoke-report.ts reads. Nothing here waits on a clock: every wait is for a frame,
// a layout, or a condition, bounded by a timeout.

import type {
  SmokeCaseResult,
  SmokeCheck,
  SmokeCommitSample,
  SmokeInspection,
  SmokeMetricsSums,
  SmokeNativeModule,
  SmokeRunOutput,
  SmokeTarget,
} from './smokeTypes';

export const SMOKE_RESULT_FILENAME = 'nuc-smoke.json';
/** Longest a case may take before it fails as timed out. */
export const SMOKE_CASE_TIMEOUT_MS = 10000;
/** The commit ring of `__nucRn.getMetrics()` (`kMaxMetricsSamples` in native/rn-cpp/NucRnRegistry.h). */
export const SMOKE_METRICS_RING = 512;

export interface SmokeLaunchConfig {
  resultFile: string;
  /** Runs only the cases whose id contains this text (empty: all). */
  only: string;
}

function readArg(props: Record<string, unknown> | undefined, key: string): string {
  const raw = props?.[key];
  return typeof raw === 'string' ? raw.trim() : '';
}

export function parseSmokeLaunchConfig(props?: Record<string, unknown>): SmokeLaunchConfig {
  const resultFile = readArg(props, 'NucSmokeResultFile');
  return {
    resultFile: resultFile.length > 0 ? resultFile : SMOKE_RESULT_FILENAME,
    only: readArg(props, 'NucSmokeOnly'),
  };
}

/** The part of `global.__nucRn` the smoke reads. */
export interface SmokeRuntime {
  readonly abiVersion: number;
  getMetrics(): { lastCommits: SmokeCommitSample[]; metaCount: number; nodeCount: number };
  resetMetrics?(): void;
  setPhaseMetrics?(enabled: boolean): boolean;
  inspectNode?(tag: number, surfaceId?: number): SmokeInspection | null;
}

export function getSmokeRuntime(): SmokeRuntime | undefined {
  return (globalThis as { __nucRn?: SmokeRuntime }).__nucRn;
}

export function nextFrame(): Promise<void> {
  return new Promise((resolve) => {
    requestAnimationFrame(() => resolve());
  });
}

/** Waits `frames` animation frames: two are enough for Fabric's mount to reach the screen. */
export async function settle(frames = 2): Promise<void> {
  for (let i = 0; i < frames; i++) {
    await nextFrame();
  }
}

/** Polls `predicate` once a frame until it holds; throws after `timeoutMs` (a failure, not a retry). */
export async function waitUntil(
  what: string,
  predicate: () => boolean,
  timeoutMs = 3000,
): Promise<void> {
  const start = Date.now();
  while (!predicate()) {
    if (Date.now() - start > timeoutMs) {
      throw new Error(`timed out after ${timeoutMs} ms waiting for ${what}`);
    }
    await nextFrame();
  }
}

export function emptySums(): SmokeMetricsSums {
  return {
    commits: 0,
    propsCloned: 0,
    fastPathCloned: 0,
    newNodes: 0,
    pendingMetaSweepIterations: 0,
    maxPendingMetaSweepIterations: 0,
    measureCalls: 0,
    layoutCalls: 0,
    foreignLeafProbes: 0,
    foreignLeafCacheHits: 0,
    foreignLeafReLayouts: 0,
    foreignLeafReuses: 0,
    cssChildClones: 0,
    cssChildInPlace: 0,
    followUpCommitsScheduled: 0,
    ringOverflow: 0,
  };
}

export function sumCommits(samples: readonly SmokeCommitSample[]): SmokeMetricsSums {
  const out = emptySums();
  out.commits = samples.length;
  out.ringOverflow = samples.length >= SMOKE_METRICS_RING ? 1 : 0;
  for (const c of samples) {
    out.propsCloned += c.propsCloned;
    out.fastPathCloned += c.fastPathCloned;
    out.newNodes += c.newNodes ?? 0;
    const sweep = c.pendingMetaSweepIterations ?? 0;
    out.pendingMetaSweepIterations += sweep;
    out.maxPendingMetaSweepIterations = Math.max(out.maxPendingMetaSweepIterations, sweep);
    const l = c.layout;
    if (l !== undefined) {
      out.measureCalls += l.measureCalls;
      out.layoutCalls += l.layoutCalls;
      out.foreignLeafProbes += l.foreignLeafProbes;
      out.foreignLeafCacheHits += l.foreignLeafCacheHits;
      out.foreignLeafReLayouts += l.foreignLeafReLayouts;
      out.foreignLeafReuses += l.foreignLeafReuses;
      out.cssChildClones += l.cssChildClones;
      out.cssChildInPlace += l.cssChildInPlace;
      out.followUpCommitsScheduled += l.followUpCommitsScheduled;
    }
  }
  return out;
}

/** Records what a case checked. A case fails when any check fails or it throws. */
export class SmokeRecorder {
  readonly checks: SmokeCheck[] = [];
  readonly metrics: Record<string, number> = {};

  constructor(private readonly pixelRatio: number) {}

  check(name: string, ok: boolean, expected?: unknown, actual?: unknown): boolean {
    this.checks.push({ name, ok, expected, actual });
    return ok;
  }

  equal(name: string, actual: unknown, expected: unknown): boolean {
    return this.check(name, Object.is(actual, expected), expected, actual);
  }

  /** `actual` within one physical pixel of `expected` (layout lands on the device's pixel grid). */
  px(name: string, actual: number, expected: number): boolean {
    const tolerance = 1 / this.pixelRatio + 1e-3;
    return this.check(name, Math.abs(actual - expected) <= tolerance, expected, actual);
  }

  /** Yoga's PixelGrid rounds a measured leaf's fractional span outwards at both edges.
   * Depending on the absolute origin, ceil(end) - floor(start) is ceil(size) or one more.
   * A size that already spans whole pixels stays exact. */
  yogaMeasuredSize(name: string, actual: number, expected: number): boolean {
    const size = expected * this.pixelRatio;
    const pixels = actual * this.pixelRatio;
    const whole = Math.abs(size - Math.round(size)) < 1e-3;
    const min = whole ? Math.round(size) : Math.ceil(size);
    const max = whole ? min : min + 1;
    const ok = Math.abs(pixels - min) < 1e-3 || Math.abs(pixels - max) < 1e-3;
    return this.check(name, ok, whole ? `${min} px` : `${min} or ${max} px`, `${pixels.toFixed(3)} px`);
  }

  atMost(name: string, actual: number, limit: number): boolean {
    return this.check(name, actual <= limit, `<= ${limit}`, actual);
  }

  atLeast(name: string, actual: number, floor: number): boolean {
    return this.check(name, actual >= floor, `>= ${floor}`, actual);
  }

  /** Stores a window's sums under `prefix.<counter>` in the case's metrics. */
  recordSums(prefix: string, sums: SmokeMetricsSums): void {
    for (const [key, value] of Object.entries(sums)) {
      this.metrics[`${prefix}.${key}`] = value;
    }
  }

  get failed(): boolean {
    return this.checks.some((c) => !c.ok);
  }
}

export interface SmokeCase<Ctx> {
  id: string;
  title: string;
  run(ctx: Ctx, rec: SmokeRecorder): Promise<void>;
}

export interface SmokeEnvironment {
  platform: string;
  rnVersion: string;
  pixelRatio: number;
  window: { width: number; height: number };
}

/**
 * The first JS error of a run that no case caught (the global error handler records it). The run's
 * result carries it, so an error between or during cases fails the run even when every case passed.
 */
export interface SmokeFatalSlot {
  text?: string;
}

export interface SmokeSuiteOptions<Ctx> {
  target: SmokeTarget;
  cases: readonly SmokeCase<Ctx>[];
  config: SmokeLaunchConfig;
  environment: SmokeEnvironment;
  native: SmokeNativeModule | undefined;
  fatal: SmokeFatalSlot;
  /** Mounts a fresh, empty stage for the case and returns its context. */
  beginCase(caseId: string): Promise<Ctx>;
  /** Unmounts the case's stage. */
  endCase(caseId: string): Promise<void>;
}

function withTimeout<T>(promise: Promise<T>, ms: number, what: string): Promise<T> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`${what} timed out after ${ms} ms`)), ms);
    promise.then(
      (value) => {
        clearTimeout(timer);
        resolve(value);
      },
      (err: unknown) => {
        clearTimeout(timer);
        reject(err);
      },
    );
  });
}

function errorText(err: unknown): string {
  if (err instanceof Error) return err.stack ? `${err.message}\n${err.stack}` : err.message;
  return String(err);
}

export function smokeLog(native: SmokeNativeModule | undefined, line: string): void {
  if (native) native.logLine(line);
  else console.log(line);
}

export async function writeSmokeOutput(
  native: SmokeNativeModule | undefined,
  resultFile: string,
  output: SmokeRunOutput,
): Promise<void> {
  if (!native) {
    console.log(`[NucSmoke] no native reporter; result:\n${JSON.stringify(output)}`);
    return;
  }
  const path = await native.writeResult(resultFile, JSON.stringify(output));
  native.logLine(`[NucSmoke] wrote ${path}`);
}

export function fatalOutput(
  target: SmokeTarget,
  environment: SmokeEnvironment,
  fatal: string,
  cases: SmokeCaseResult[] = [],
): SmokeRunOutput {
  return { schema: 1, target, ...environment, durationMs: 0, cases, fatal };
}

/** Runs every case once, in order, and writes the result. A failing case does not stop the run. */
export async function runSmokeSuite<Ctx>(opts: SmokeSuiteOptions<Ctx>): Promise<SmokeRunOutput> {
  const started = Date.now();
  const results: SmokeCaseResult[] = [];
  const selected = opts.cases.filter((c) => opts.config.only === '' || c.id.includes(opts.config.only));
  smokeLog(opts.native, `[NucSmoke] START ${opts.target} cases=${selected.map((c) => c.id).join(',')}`);
  for (const smokeCase of selected) {
    const caseStart = Date.now();
    const rec = new SmokeRecorder(opts.environment.pixelRatio);
    let error: string | undefined;
    try {
      const ctx = await opts.beginCase(smokeCase.id);
      await withTimeout(smokeCase.run(ctx, rec), SMOKE_CASE_TIMEOUT_MS, smokeCase.id);
    } catch (err) {
      error = errorText(err);
    }
    try {
      await opts.endCase(smokeCase.id);
    } catch (err) {
      error = (error ? `${error}\n` : '') + `unmount: ${errorText(err)}`;
    }
    const status: SmokeCaseResult['status'] = error !== undefined || rec.failed ? 'fail' : 'pass';
    const result: SmokeCaseResult = {
      id: smokeCase.id,
      title: smokeCase.title,
      status,
      durationMs: Date.now() - caseStart,
      checks: rec.checks,
      metrics: rec.metrics,
      ...(error !== undefined ? { error } : {}),
    };
    results.push(result);
    const passed = rec.checks.filter((c) => c.ok).length;
    smokeLog(
      opts.native,
      `[NucSmoke] ${smokeCase.id} ${status.toUpperCase()} ${passed}/${rec.checks.length} ${result.durationMs}ms` +
        (error !== undefined ? ` error=${error.split('\n')[0]}` : ''),
    );
    for (const c of rec.checks) {
      if (!c.ok) {
        smokeLog(
          opts.native,
          `[NucSmoke]   failed ${c.name}: expected ${JSON.stringify(c.expected)} actual ${JSON.stringify(c.actual)}`,
        );
      }
    }
  }
  const output: SmokeRunOutput = {
    schema: 1,
    target: opts.target,
    ...opts.environment,
    durationMs: Date.now() - started,
    cases: results,
    ...(opts.fatal.text !== undefined ? { fatal: opts.fatal.text } : {}),
  };
  const failed = results.filter((r) => r.status === 'fail').length;
  await writeSmokeOutput(opts.native, opts.config.resultFile, output);
  smokeLog(
    opts.native,
    `[NucSmoke] DONE pass=${results.length - failed} fail=${failed}` + (output.fatal !== undefined ? ' fatal=1' : ''),
  );
  return output;
}

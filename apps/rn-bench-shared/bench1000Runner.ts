// Deterministic 1000-card benchmark runner shared by rn-full, rn-lite, and rn-stock.
// Pure TypeScript (no JSX) so every app compiles it under its own JSX runtime without overhead.

import {
  emptyFrameSummary,
  normalizeFrameSummary,
  summarizeCommitSamples,
  summarizeMetric,
} from './bench1000Stats';
import {
  BENCH_1000_DEFAULT_RUNS,
  BENCH_1000_DEFAULT_SIZES,
  BENCH_1000_RESULT_FILENAME,
  BENCH_1000_SETTLE_BETWEEN_STEPS_MS,
  BENCH_1000_SETTLE_BEFORE_MOUNT_MS,
  BENCH_1000_STEPS,
  bench1000ExpectedElements,
} from './bench1000Tokens';
import type {
  Bench1000CaseResult,
  Bench1000CommitSample,
  Bench1000LaunchConfig,
  Bench1000ListState,
  Bench1000Mode,
  Bench1000ModeOption,
  Bench1000NativeReporter,
  Bench1000RunOutput,
  Bench1000RuntimeLike,
  Bench1000StepName,
  Bench1000StepResult,
  Bench1000Target,
} from './bench1000Types';

export const INITIAL_BENCH_1000_LIST_STATE: Bench1000ListState = {
  show: false,
  n: 0,
  mode: 'flex',
  wide: false,
  bump: false,
  allPad: false,
  resized: false,
  dark: false,
};

function readRawArg(
  props: Record<string, unknown> | undefined,
  ...keys: string[]
): unknown {
  if (!props) return undefined;
  for (const key of keys) {
    if (key in props && props[key] !== undefined && props[key] !== null && props[key] !== '') {
      return props[key];
    }
  }
  return undefined;
}

function parseBoolArg(value: unknown): boolean {
  if (typeof value === 'boolean') return value;
  if (typeof value === 'number') return value !== 0;
  if (typeof value === 'string') {
    const normalized = value.trim().toLowerCase();
    return normalized === '1' || normalized === 'true' || normalized === 'yes';
  }
  return false;
}

function parsePositiveInt(value: unknown, fallback: number): number {
  const n = typeof value === 'number' ? value : Number(String(value ?? '').trim());
  if (!Number.isFinite(n) || n <= 0) return fallback;
  return Math.floor(n);
}

function parseSizesArg(value: unknown): number[] {
  if (Array.isArray(value)) {
    const parsed = value
      .map((item) => parsePositiveInt(item, 0))
      .filter((n) => n > 0);
    if (parsed.length > 0) return parsed;
  }
  if (typeof value === 'string' && value.trim().length > 0) {
    const parsed = value
      .split(',')
      .map((part) => parsePositiveInt(part, 0))
      .filter((n) => n > 0);
    if (parsed.length > 0) return parsed;
  }
  if (typeof value === 'number' && Number.isFinite(value) && value > 0) {
    return [Math.floor(value)];
  }
  return [...BENCH_1000_DEFAULT_SIZES];
}

function parseModeOption(value: unknown): Bench1000ModeOption {
  const s = String(value ?? '').trim().toLowerCase();
  if (s === 'grid' || s === 'both') return s;
  return 'flex';
}

export function parseBench1000LaunchConfig(
  props?: Record<string, unknown>,
): Bench1000LaunchConfig {
  const autoRun = parseBoolArg(readRawArg(props, 'NucBench1000', 'nucBench1000'));
  const runs = parsePositiveInt(
    readRawArg(props, 'NucBenchRuns', 'nucBenchRuns'),
    BENCH_1000_DEFAULT_RUNS,
  );
  const sizes = parseSizesArg(readRawArg(props, 'NucBenchSizes', 'nucBenchSizes'));
  const modeOption = parseModeOption(readRawArg(props, 'NucBenchMode', 'nucBenchMode'));
  const onlyRaw = readRawArg(props, 'NucBenchOnly', 'nucBenchOnly');
  const only = typeof onlyRaw === 'string' ? onlyRaw.trim() : '';
  const delayRaw = readRawArg(props, 'NucBenchDelay', 'nucBenchDelay');
  const delayParsed = Number(delayRaw ?? 0);
  const delayMs = Number.isFinite(delayParsed) && delayParsed > 0 ? Math.floor(delayParsed) : 0;
  const resultFileRaw = readRawArg(props, 'NucBenchResultFile', 'nucBenchResultFile');
  const resultFile =
    typeof resultFileRaw === 'string' && resultFileRaw.trim().length > 0
      ? resultFileRaw.trim()
      : BENCH_1000_RESULT_FILENAME;

  return {
    autoRun,
    runs,
    sizes,
    modeOption,
    only,
    delayMs,
    resultFile,
  };
}

export function nowMs(): number {
  const perf = (globalThis as { performance?: { now?: () => number } }).performance;
  if (typeof perf?.now === 'function') {
    return perf.now();
  }
  return Date.now();
}

export function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => {
    setTimeout(resolve, ms);
  });
}

/**
 * Waits for two animation frames after React's layout commit so Fabric's UI-thread mount
 * transaction and native painting have completed on screen.
 */
export function waitForPresentedFrame(): Promise<number> {
  const raf = (
    globalThis as { requestAnimationFrame?: (cb: (ts: number) => void) => number }
  ).requestAnimationFrame;
  if (typeof raf !== 'function') {
    return sleep(16).then(() => nowMs());
  }
  return new Promise((resolve) => {
    raf(() => {
      raf(() => {
        resolve(nowMs());
      });
    });
  });
}

export function getNucBenchRuntime(): Bench1000RuntimeLike | undefined {
  return (globalThis as { __nucRn?: Bench1000RuntimeLike }).__nucRn;
}

export function resolveModesForTarget(
  target: Bench1000Target,
  modeOption: Bench1000ModeOption,
): Bench1000Mode[] {
  if (target !== 'rn-full') {
    return ['flex'];
  }
  if (modeOption === 'both') return ['flex', 'grid'];
  if (modeOption === 'grid') return ['grid'];
  return ['flex'];
}

export interface Bench1000StepMeasureResult {
  jsCommitMs: number;
  wallMs: number;
}

export interface RunBench1000Options {
  target: Bench1000Target;
  label: string;
  platform: string;
  config: Bench1000LaunchConfig;
  reporter?: Bench1000NativeReporter;
  runtime?: Bench1000RuntimeLike;
  /** Maximum milliseconds allowed for a single step before aborting with an error (default 30000). */
  stepTimeoutMs?: number;
  /**
   * Triggers a React state patch and resolves with `jsCommitMs` (render start to useLayoutEffect)
   * and `wallMs` (render start to double-rAF after useLayoutEffect).
   */
  runReactStep: (patch: Partial<Bench1000ListState>) => Promise<Bench1000StepMeasureResult>;
  /**
   * Optional direct theme flip handler (used by @nucss/rn and @nucss/rn-lite via
   * documentElement.setAttribute('data-theme', ...), avoiding unnecessary React re-renders).
   * When omitted (stock StyleSheet), `runReactStep({ dark })` is used instead.
   */
  runDirectThemeStep?: (dark: boolean) => Promise<Bench1000StepMeasureResult>;
  /**
   * Resets theme back to light between runs (not timed).
   */
  resetThemeLight?: () => void;
  onStatusLine?: (line: string) => void;
}

const DEFAULT_STEP_TIMEOUT_MS = 30_000;

function withStepTimeout<T>(
  promise: Promise<T>,
  timeoutMs: number,
  stepLabel: string,
): Promise<T> {
  if (!Number.isFinite(timeoutMs) || timeoutMs <= 0) {
    return promise;
  }
  return new Promise<T>((resolve, reject) => {
    const timer = setTimeout(() => {
      reject(new Error(`Step "${stepLabel}" timed out after ${timeoutMs}ms`));
    }, timeoutMs);
    promise.then(
      (value) => {
        clearTimeout(timer);
        resolve(value);
      },
      (err) => {
        clearTimeout(timer);
        reject(err);
      },
    );
  });
}

export async function runBench1000Suite(
  options: RunBench1000Options,
): Promise<Bench1000RunOutput> {
  const {
    target,
    label,
    platform,
    config,
    reporter,
    runtime = getNucBenchRuntime(),
    stepTimeoutMs = DEFAULT_STEP_TIMEOUT_MS,
    runReactStep,
    runDirectThemeStep,
    resetThemeLight,
    onStatusLine,
  } = options;

  const log = (msg: string): void => {
    onStatusLine?.(msg);
    if (reporter?.logLine) {
      reporter.logLine(msg);
    } else if (runtime?.log) {
      runtime.log(msg);
    } else {
      console.log(msg);
    }
  };

  if (config.delayMs > 0) {
    await sleep(config.delayMs);
  }

  const modes = resolveModesForTarget(target, config.modeOption);
  const caseResults: Bench1000CaseResult[] = [];
  let suiteError: string | undefined;
  log(`[NucBench1000] starting ${label} (${target}/${platform}), runs=${config.runs}, sizes=${config.sizes.join(',')}, modes=${modes.join(',')}`);

  try {
    for (const n of config.sizes) {
      for (const mode of modes) {
        const variant = `${target}-${mode}`;
        const caseKey = `${variant}/${n}`;
        if (config.only !== '' && !caseKey.includes(config.only)) {
          continue;
        }

        const jsSamples: Record<Bench1000StepName, number[]> = {
          mount: [],
          'relayout all': [],
          'one card': [],
          'all cards padding': [],
          'theme flip': [],
          resize: [],
          unmount: [],
        };
        const wallSamples: Record<Bench1000StepName, number[]> = {
          mount: [],
          'relayout all': [],
          'one card': [],
          'all cards padding': [],
          'theme flip': [],
          resize: [],
          unmount: [],
        };
        const commitSamples: Record<Bench1000StepName, Bench1000CommitSample[]> = {
          mount: [],
          'relayout all': [],
          'one card': [],
          'all cards padding': [],
          'theme flip': [],
          resize: [],
          unmount: [],
        };

        let observedNodeCount: number | null = null;
        let ruleCount: number | null = null;
        let rawFrames: Partial<Bench1000CaseResult['frames']> | null = null;

        reporter?.startFrameMonitor?.();
        try {
          const executeStep = async (
            stepName: Bench1000StepName,
            fn: () => Promise<Bench1000StepMeasureResult>,
          ): Promise<void> => {
            runtime?.resetMetrics?.();
            const timing = await withStepTimeout(fn(), stepTimeoutMs, `${caseKey}:${stepName}`);
            jsSamples[stepName].push(timing.jsCommitMs);
            wallSamples[stepName].push(timing.wallMs);

            const metrics = runtime?.getMetrics?.();
            if (metrics) {
              if (typeof metrics.ruleCount === 'number' && metrics.ruleCount > 0) {
                ruleCount = metrics.ruleCount;
              }
              if (
                stepName === 'mount' &&
                typeof metrics.nodeCount === 'number' &&
                metrics.nodeCount > 0
              ) {
                observedNodeCount = metrics.nodeCount;
              }
              const commits = metrics.lastCommits ?? [];
              for (const commit of commits) {
                if (commit.totalUs > 0) {
                  commitSamples[stepName].push(commit);
                }
              }
            }
          };

          for (let r = 0; r < config.runs; r++) {
            resetThemeLight?.();
            await sleep(BENCH_1000_SETTLE_BEFORE_MOUNT_MS);

            await executeStep('mount', () =>
              runReactStep({
                show: true,
                n,
                mode,
                wide: false,
                bump: false,
                allPad: false,
                resized: false,
                dark: false,
              }),
            );
            await sleep(BENCH_1000_SETTLE_BETWEEN_STEPS_MS);

            await executeStep('relayout all', () => runReactStep({ wide: true }));
            await sleep(BENCH_1000_SETTLE_BETWEEN_STEPS_MS);

            await executeStep('one card', () => runReactStep({ bump: true }));
            await sleep(BENCH_1000_SETTLE_BETWEEN_STEPS_MS);

            await executeStep('all cards padding', () => runReactStep({ allPad: true }));
            await sleep(BENCH_1000_SETTLE_BETWEEN_STEPS_MS);

            await executeStep('theme flip', () =>
              runDirectThemeStep ? runDirectThemeStep(true) : runReactStep({ dark: true }),
            );
            await sleep(BENCH_1000_SETTLE_BETWEEN_STEPS_MS);

            await executeStep('resize', () => runReactStep({ resized: true }));
            await sleep(BENCH_1000_SETTLE_BETWEEN_STEPS_MS);

            await executeStep('unmount', () =>
              runReactStep({
                show: false,
                wide: false,
                bump: false,
                allPad: false,
                resized: false,
                dark: false,
              }),
            );
            resetThemeLight?.();
          }
        } finally {
          if (reporter?.stopFrameMonitor) {
            try {
              rawFrames = await reporter.stopFrameMonitor();
            } catch (stopErr) {
              log(`[NucBench1000] stopFrameMonitor error: ${String(stopErr)}`);
            }
          }
        }

        const frames = rawFrames ? normalizeFrameSummary(rawFrames) : emptyFrameSummary();

        const steps = {} as Record<Bench1000StepName, Bench1000StepResult>;
        for (const stepName of BENCH_1000_STEPS) {
          steps[stepName] = {
            step: stepName,
            jsCommitMs: summarizeMetric(jsSamples[stepName]),
            wallMs: summarizeMetric(wallSamples[stepName]),
            commitHook: summarizeCommitSamples(commitSamples[stepName]),
          };
        }

        const caseResult: Bench1000CaseResult = {
          cards: n,
          variant,
          mode,
          expectedElements: bench1000ExpectedElements(n),
          observedNodeCount,
          ruleCount,
          firstRunMountJsMs: jsSamples.mount[0] ?? 0,
          firstRunMountWallMs: wallSamples.mount[0] ?? 0,
          steps,
          frames,
        };
        caseResults.push(caseResult);

        const summaryLine =
          `[NucBench1000] ${caseKey}: ` +
          BENCH_1000_STEPS.map(
            (stepName) =>
              `${stepName} js=${steps[stepName].jsCommitMs.p50.toFixed(1)}ms wall=${steps[stepName].wallMs.p50.toFixed(1)}ms`,
          ).join(' | ');
        log(summaryLine);
      }
    }
  } catch (err) {
    suiteError = err instanceof Error ? err.message : String(err);
    log(`[NucBench1000] ERROR ${suiteError}`);
  }

  const output: Bench1000RunOutput = {
    format: 1,
    target,
    label,
    platform,
    runs: config.runs,
    sizes: config.sizes,
    timestamp: new Date().toISOString(),
    ...(suiteError !== undefined ? { error: suiteError } : {}),
    results: caseResults,
  };

  const targetFile = config.resultFile || BENCH_1000_RESULT_FILENAME;
  const payload = JSON.stringify(output, null, 2);
  if (reporter?.writeResult) {
    try {
      const writtenPath = await reporter.writeResult(targetFile, payload);
      log(`[NucBench1000] DONE file=${writtenPath ?? targetFile}`);
    } catch (err) {
      log(`[NucBench1000] writeResult error: ${String(err)}`);
    }
  } else {
    log(`[NucBench1000] DONE (no native reporter)`);
  }

  return output;
}

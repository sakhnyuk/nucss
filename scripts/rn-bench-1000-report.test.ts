import { describe, expect, test } from 'bun:test';
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import {
  parseBench1000LaunchConfig,
  resolveModesForTarget,
  runBench1000Suite,
} from '../apps/rn-bench-shared/bench1000Runner';
import {
  median,
  percentile,
  quantile,
  summarizeCommitSamples,
  summarizeMetric,
} from '../apps/rn-bench-shared/bench1000Stats';
import {
  BENCH_1000_STEPS,
  bench1000CardSubtitle,
  bench1000CardTitle,
  bench1000ExpectedElements,
  bench1000HasBadge,
} from '../apps/rn-bench-shared/bench1000Tokens';
import type {
  Bench1000CommitSample,
  Bench1000RunOutput,
  Bench1000Target,
} from '../apps/rn-bench-shared/bench1000Types';
import {
  aggregateBench1000Runs,
  parseAndroidGfxInfo,
  parseNitroRefJson,
  renderBench1000Markdown,
} from './rn-bench-1000-report';

const ROOT = resolve(import.meta.dir, '..');

function makeSyntheticRun(
  target: Bench1000Target,
  mode: 'flex' | 'grid',
  sizes: number[],
  baseMs: number,
  withCommits: boolean,
  frameSource: 'cadisplaylink' | 'choreographer' = 'cadisplaylink',
): Bench1000RunOutput {
  const results = sizes.map((cards) => {
    const steps = {} as Bench1000RunOutput['results'][number]['steps'];
    for (let i = 0; i < BENCH_1000_STEPS.length; i++) {
      const step = BENCH_1000_STEPS[i]!;
      const jsSamples = [baseMs * 1.4, baseMs, baseMs * 1.05, baseMs * 0.95, baseMs * 1.1];
      const wallSamples = jsSamples.map((x) => x + 16.5);
      const commits: Bench1000CommitSample[] = withCommits
        ? [
            {
              commitIndex: i + 1,
              totalNodes: bench1000ExpectedElements(cards),
              visitedNodes: cards,
              skippedSubtrees: 0,
              changedNodes: cards,
              propsCloned: cards,
              fastPathCloned: Math.floor(cards * 0.9),
              totalUs: baseMs * 250,
              diffWalkUs: baseMs * 50,
              engineUs: baseMs * 100,
              cloneUs: baseMs * 100,
              wasSkippedFastPath: false,
            },
          ]
        : [];
      steps[step] = {
        step,
        jsCommitMs: summarizeMetric(jsSamples),
        wallMs: summarizeMetric(wallSamples),
        commitHook: summarizeCommitSamples(commits),
      };
    }

    return {
      cards,
      variant: `${target}-${mode}`,
      mode,
      expectedElements: bench1000ExpectedElements(cards),
      observedNodeCount: withCommits ? bench1000ExpectedElements(cards) : null,
      ruleCount: withCommits ? 140 : null,
      firstRunMountJsMs: baseMs * 1.4,
      firstRunMountWallMs: baseMs * 1.4 + 16.5,
      steps,
      frames: {
        source: frameSource,
        targetFps: frameSource === 'cadisplaylink' ? 120 : 60,
        totalFrames: cards === 1000 ? 240 : 80,
        droppedFrames: cards === 1000 ? 6 : 2,
        jankyPct: 2.5,
        frameP50Ms: frameSource === 'cadisplaylink' ? 8.3 : 16.7,
        frameP90Ms: 12.1,
        frameP95Ms: 14.2,
        worstFrameMs: 28.4,
      },
    };
  });

  return {
    format: 1,
    target,
    label: target,
    platform: frameSource === 'cadisplaylink' ? 'ios' : 'android',
    runs: 5,
    sizes,
    timestamp: '2026-12-12T00:00:00.000Z',
    results,
  };
}

describe('bench1000 tokens and stats', () => {
  test('expected element counts include b1k-wrap + b1k-list + card tree', () => {
    expect(bench1000ExpectedElements(200)).toBe(1069);
    expect(bench1000ExpectedElements(1000)).toBe(5336);
    expect(bench1000HasBadge(0)).toBe(true);
    expect(bench1000HasBadge(1)).toBe(false);
    expect(bench1000HasBadge(3)).toBe(true);
    expect(bench1000CardTitle(7)).toBe('Card title number 7');
    expect(bench1000CardSubtitle(7)).toBe('A subtitle with a few more words to wrap 7');
  });

  test('median, quantile, and percentile computations', () => {
    const xs = [100, 10, 30, 20, 40, 50, 60];
    expect(median(xs)).toBe(40);
    expect(quantile(xs, 0.1)).toBe(20);
    expect(quantile(xs, 0.9)).toBe(60);
    expect(percentile(xs, 95)).toBe(100);
    const summary = summarizeMetric(xs);
    expect(summary.p50).toBe(40);
    expect(summary.p10).toBe(20);
    expect(summary.p90).toBe(60);
    expect(summary.max).toBe(100);
    expect(summary.samples).toEqual(xs);
  });

  test('parseBench1000LaunchConfig handles strings, numbers, and defaults', () => {
    expect(parseBench1000LaunchConfig(undefined)).toEqual({
      autoRun: false,
      runs: 7,
      sizes: [200, 1000],
      modeOption: 'flex',
      only: '',
      delayMs: 0,
      resultFile: 'nuc-bench-1000.json',
    });
    expect(
      parseBench1000LaunchConfig({
        NucBench1000: '1',
        NucBenchRuns: '3',
        NucBenchSizes: '1000',
        NucBenchMode: 'both',
        NucBenchOnly: 'rn-full',
        NucBenchDelay: '250',
        NucBenchResultFile: 'custom-run.json',
      }),
    ).toEqual({
      autoRun: true,
      runs: 3,
      sizes: [1000],
      modeOption: 'both',
      only: 'rn-full',
      delayMs: 250,
      resultFile: 'custom-run.json',
    });
    expect(resolveModesForTarget('rn-full', 'both')).toEqual(['flex', 'grid']);
    expect(resolveModesForTarget('rn-lite', 'both')).toEqual(['flex']);
    expect(resolveModesForTarget('rn-stock', 'grid')).toEqual(['flex']);
  });
});

describe('runBench1000Suite', () => {
  test('executes all 7 steps, captures first-run mount and native commit metrics, and writes JSON', async () => {
    let writtenFile = '';
    let writtenBody = '';
    let resetCount = 0;
    let themeResetCount = 0;
    const stepLog: string[] = [];

    const out = await runBench1000Suite({
      target: 'rn-full',
      label: '@nucss/rn',
      platform: 'ios',
      config: {
        autoRun: true,
        runs: 2,
        sizes: [200],
        modeOption: 'flex',
        only: '',
        delayMs: 0,
        resultFile: 'nuc-bench-1000.json',
      },
      reporter: {
        startFrameMonitor: () => {},
        stopFrameMonitor: async () => ({
          source: 'cadisplaylink',
          targetFps: 120,
          totalFrames: 120,
          droppedFrames: 2,
          frameP50Ms: 8.3,
          frameP90Ms: 9.1,
          frameP95Ms: 11.0,
          worstFrameMs: 19.2,
        }),
        writeResult: async (filename, contents) => {
          writtenFile = filename;
          writtenBody = contents;
          return `/tmp/${filename}`;
        },
        logLine: () => {},
      },
      runtime: {
        resetMetrics: () => {
          resetCount += 1;
        },
        getMetrics: () => ({
          ruleCount: 95,
          nodeCount: 1069,
          lastCommits: [
            {
              commitIndex: resetCount,
              totalNodes: 1069,
              visitedNodes: 200,
              skippedSubtrees: 0,
              changedNodes: 200,
              propsCloned: 200,
              fastPathCloned: 180,
              totalUs: 1200,
              diffWalkUs: 200,
              engineUs: 500,
              cloneUs: 500,
              wasSkippedFastPath: false,
            },
          ],
        }),
      },
      runReactStep: async (patch) => {
        stepLog.push(JSON.stringify(patch));
        const js = patch.show && !patch.wide ? (stepLog.length === 1 ? 42 : 25) : 10;
        return { jsCommitMs: js, wallMs: js + 12 };
      },
      runDirectThemeStep: async () => {
        stepLog.push('theme');
        return { jsCommitMs: 2.5, wallMs: 10.5 };
      },
      resetThemeLight: () => {
        themeResetCount += 1;
      },
    });

    expect(out.format).toBe(1);
    expect(out.error).toBeUndefined();
    expect(out.results).toHaveLength(1);
    const res = out.results[0]!;
    expect(res.expectedElements).toBe(1069);
    expect(res.firstRunMountJsMs).toBe(42);
    expect(res.firstRunMountWallMs).toBe(54);
    expect(res.observedNodeCount).toBe(1069);
    expect(res.ruleCount).toBe(95);
    expect(res.frames.droppedFrames).toBe(2);
    expect(res.steps['theme flip'].jsCommitMs.samples).toEqual([2.5, 2.5]);
    expect(res.steps.mount.commitHook?.sampleCount).toBe(2);
    expect(res.steps.mount.commitHook?.p10Us).toBe(1200);
    expect(res.steps.mount.commitHook?.p90Us).toBe(1200);
    expect(resetCount).toBe(14);
    expect(themeResetCount).toBe(4);
    expect(writtenFile).toBe('nuc-bench-1000.json');
    expect(JSON.parse(writtenBody).target).toBe('rn-full');
  });

  test('stops frame monitor and writes JSON with error when a step throws or times out', async () => {
    let stopCalls = 0;
    let writtenBody = '';

    const out = await runBench1000Suite({
      target: 'rn-stock',
      label: 'stock',
      platform: 'android',
      stepTimeoutMs: 40,
      config: {
        autoRun: true,
        runs: 1,
        sizes: [200],
        modeOption: 'flex',
        only: '',
        delayMs: 0,
        resultFile: 'err-run.json',
      },
      reporter: {
        startFrameMonitor: () => {},
        stopFrameMonitor: async () => {
          stopCalls += 1;
          return { source: 'choreographer', totalFrames: 5, droppedFrames: 0 };
        },
        writeResult: async (_filename, contents) => {
          writtenBody = contents;
        },
        logLine: () => {},
      },
      runReactStep: async () => new Promise(() => {}),
    });

    expect(stopCalls).toBe(1);
    expect(out.error).toContain('timed out after 40ms');
    const parsed = JSON.parse(writtenBody) as Bench1000RunOutput;
    expect(parsed.error).toContain('timed out after 40ms');
  });
});

describe('report parser and aggregator', () => {
  test('parseAndroidGfxInfo parses framestats PROFILEDATA and ignores outlier flag bit 0', () => {
    const sample = `
Total frames rendered: 100
Janky frames: 8 (8.00%)
---PROFILEDATA---
Flags,IntendedVsync,Vsync,OldestInputEvent,NewestInputEvent,HandleInputStart,AnimationStart,PerformTraversalsStart,DrawStart,SyncQueued,SyncStart,IssueDrawCommandsStart,SwapBuffers,FrameCompleted,DequeueBufferDuration,QueueBufferDuration,
1,1000000000,1000000000,0,0,0,0,0,0,0,0,1005000000,1050000000,1090000000,0,0,
0,2000000000,2000000000,0,0,0,0,0,0,0,0,2005000000,2007000000,2012000000,0,0,
0,3000000000,3000000000,0,0,0,0,0,0,0,0,3005000000,3008000000,3015000000,0,0,
0,4000000000,4000000000,0,0,0,0,0,0,0,0,4005000000,4010000000,4024000000,0,0,
---PROFILEDATA---
`;
    const parsed = parseAndroidGfxInfo(sample);
    expect(parsed.source).toBe('gfxinfo');
    expect(parsed.totalFrames).toBe(100);
    expect(parsed.droppedFrames).toBe(8);
    expect(parsed.jankyPct).toBeCloseTo(8.0, 2);
    expect(parsed.frameP50Ms).toBeCloseTo(15.0, 1);
    expect(parsed.worstFrameMs).toBeCloseTo(24.0, 1);
    expect(parsed.cmdP50Ms).toBeCloseTo(3.0, 1);
    expect(parsed.over16msPct).toBeCloseTo(33.33, 1);
    expect(parsed.profiledFrames).toBe(3);
  });

  test('parseNitroRefJson supports raw nuc-bench-app.json and app-run.ts formats', () => {
    const rawApp = {
      label: 'nucss provider',
      results: [
        {
          cards: 1000,
          variant: 'nucss classes',
          samples: {
            mount: [195, 197, 200],
            'relayout all': [40, 42, 44],
          },
        },
      ],
    };
    const rowsA = parseNitroRefJson(rawApp);
    expect(rowsA).toHaveLength(1);
    expect(rowsA[0]!.steps.mount!.p50).toBe(197);

    const appRun = {
      scenarios: [
        {
          name: 'app/layout/style props/1000',
          timings: [{ op: 'mount', samples_ns: [170_000_000, 173_000_000, 176_000_000] }],
        },
      ],
    };
    const rowsB = parseNitroRefJson(appRun);
    expect(rowsB).toHaveLength(1);
    expect(rowsB[0]!.cards).toBe(1000);
    expect(rowsB[0]!.steps.mount!.p50).toBeCloseTo(173, 2);
  });

  test('keeps whole-run Android gfxinfo separate from per-case Choreographer metrics and renders p10-p90 + notes', () => {
    const runs: Bench1000RunOutput[] = [
      makeSyntheticRun('rn-full', 'flex', [200, 1000], 30, true, 'choreographer'),
      makeSyntheticRun('rn-full', 'flex', [200, 1000], 32, true, 'choreographer'),
      makeSyntheticRun('rn-lite', 'flex', [200, 1000], 26, true, 'choreographer'),
      makeSyntheticRun('rn-stock', 'flex', [200, 1000], 22, false, 'choreographer'),
      makeSyntheticRun('rn-full', 'grid', [1000], 35, true, 'choreographer'),
    ];
    const gfx = parseAndroidGfxInfo(`
Total frames rendered: 174
Janky frames: 108 (62.07%)
---PROFILEDATA---
Flags,IntendedVsync,Vsync,OldestInputEvent,NewestInputEvent,HandleInputStart,AnimationStart,PerformTraversalsStart,DrawStart,SyncQueued,SyncStart,IssueDrawCommandsStart,SwapBuffers,FrameCompleted,DequeueBufferDuration,QueueBufferDuration,
0,2000000000,2000000000,0,0,0,0,0,0,0,0,2005000000,2007000000,2018000000,0,0,
---PROFILEDATA---
`);
    const nitroRef = parseNitroRefJson({
      label: 'nucss provider',
      results: [
        {
          cards: 1000,
          variant: 'nucss classes',
          samples: {
            mount: [197, 198, 199],
            'relayout all': [41, 42, 43],
            'one card': [10, 11, 12],
            'all cards padding': [38, 39, 40],
            unmount: [12, 13, 14],
          },
        },
      ],
    });

    const report = aggregateBench1000Runs(runs, {
      gfxInfoByTarget: { 'rn-full': [gfx] },
      nitroRef,
      metadata: { device: 'Test Device', platform: 'android', nitroPin: '15814d51d052' },
    });

    // Per-case frames must stay Choreographer (240 for 1000, 80 for 200), NOT overwritten by gfxinfo (174).
    const full1000 = report.rows.find((r) => r.variant === 'rn-full-flex' && r.cards === 1000)!;
    const full200 = report.rows.find((r) => r.variant === 'rn-full-flex' && r.cards === 200)!;
    expect(full1000.rounds).toBe(2);
    expect(full1000.frames.source).toBe('choreographer');
    expect(full1000.frames.totalFrames).toBe(480);
    expect(full200.frames.source).toBe('choreographer');
    expect(full200.frames.totalFrames).toBe(160);

    // Whole-run gfxinfo is stored once per target.
    expect(report.wholeRunGfxInfo).toHaveLength(1);
    expect(report.wholeRunGfxInfo[0]!.target).toBe('rn-full');
    expect(report.wholeRunGfxInfo[0]!.frames.totalFrames).toBe(174);

    const md = renderBench1000Markdown(report);
    expect(md).toContain('**nitroPin:** 15814d51d052');
    expect(md).toContain('## 1000 cards (5336 elements)');
    expect(md).toContain('## 200 cards (1069 elements)');
    expect(md).toContain('p50, p10–p90, max ms');
    expect(md).toContain('theme flip (idiomatic)*');
    expect(md).toContain('FastPath / Cloned (sum over commits)');
    expect(md).toContain('First-Run Mount (js / wall)');
    expect(md).toContain('Whole-run process gfxinfo (startup + all cases)');
    expect(md).toContain('Total / Janky (whole run)');
    expect(md).toContain('last 1f');
    expect(md).toContain('Frame latency p50 / p90 / worst (last N)');
    expect(md).toContain('## Methodology Notes');
    expect(md).toContain("NitroUI's 1000-card `BenchScreen` has no `theme flip` step");
    expect(md).not.toContain('DashboardBench');
    expect(md).toContain('NitroUI nucss classes');
    expect(md).toContain('### Optional CSS Grid Mode');
  });

  test('legacy CommitHook fallback without p10/p90 omits duplicate p95 when p95 === max', () => {
    const run = makeSyntheticRun('rn-full', 'flex', [1000], 30, true);
    const mountHook = run.results[0]!.steps.mount.commitHook!;
    delete mountHook.p10Us;
    delete mountHook.p90Us;
    mountHook.p95Us = mountHook.maxUs;
    const report = aggregateBench1000Runs([run]);
    const md = renderBench1000Markdown(report);
    expect(md).toContain('(max 7.50) ms');
    expect(md).not.toContain('(p95 7.50, max 7.50)');
  });

  test('stock StyleSheet baseline app has zero @nucss dependencies and config hooks', () => {
    const pkgPath = resolve(ROOT, 'apps/rn-stock-bench/package.json');
    const metroPath = resolve(ROOT, 'apps/rn-stock-bench/metro.config.js');
    const tsconfigPath = resolve(ROOT, 'apps/rn-stock-bench/tsconfig.json');
    expect(existsSync(pkgPath)).toBe(true);
    expect(existsSync(metroPath)).toBe(true);
    expect(existsSync(tsconfigPath)).toBe(true);

    const pkg = JSON.parse(readFileSync(pkgPath, 'utf8')) as {
      dependencies?: Record<string, string>;
      devDependencies?: Record<string, string>;
    };
    const allDeps = [
      ...Object.keys(pkg.dependencies ?? {}),
      ...Object.keys(pkg.devDependencies ?? {}),
    ];
    expect(allDeps.some((name) => name.startsWith('@nucss/'))).toBe(false);

    const metroSrc = readFileSync(metroPath, 'utf8');
    expect(metroSrc).not.toContain('@nucss/');
    expect(metroSrc).not.toContain('withNucss');

    const tsconfigSrc = readFileSync(tsconfigPath, 'utf8');
    expect(tsconfigSrc).not.toContain('@nucss/');
  });

  test('rn-full-bench and rn-lite-bench share identical .b1k-* flex parity CSS variables and selectors', () => {
    const fullCss = readFileSync(resolve(ROOT, 'apps/rn-full-bench/src/global.css'), 'utf8');
    const liteCss = readFileSync(resolve(ROOT, 'apps/rn-lite-bench/src/global.css'), 'utf8');
    const requiredSnippets = [
      '--b1k-card-bg: #f0f0f3;',
      '--b1k-title-color: #000000;',
      '--b1k-sub-color: #8b8d98;',
      '--b1k-avatar-bg: #5b8def;',
      '--b1k-badge-bg: #e5484d;',
      '--b1k-card-bg: #1e293b;',
      '.b1k-list-wide',
      '.b1k-list-padded',
      '.b1k-card-bump',
      '.b1k-wrap-resized',
    ];
    for (const snippet of requiredSnippets) {
      expect(fullCss).toContain(snippet);
      expect(liteCss).toContain(snippet);
    }
  });

  test('rn-bench-1000.sh uses devicectl -- separator, speed dexopt, neutral DerivedData path, and nitroPin', () => {
    const sh = readFileSync(resolve(ROOT, 'scripts/rn-bench-1000.sh'), 'utf8');
    expect(sh).toContain('"$bundle" -- "${launch_args[@]}"');
    expect(sh).toContain('cmd package compile -m speed -f "$pkg"');
    expect(sh).toContain('/tmp/nucss-rn-bench1000-dd');
    expect(sh).toContain('nitroPin=$NITRO_PIN');
    expect(sh).toContain('rotated_targets_for_round');
    expect(sh).toContain('--target-pause');
    expect(sh).toContain('trap cleanup_on_exit EXIT');
    expect(sh).toContain("trap 'exit 130' INT");
    expect(sh).toContain("trap 'exit 143' TERM");
    expect(sh).toContain('custom --derived-data paths are left intact');
  });

  test('rn-bench-1000.sh validates --rounds and --target-pause and traps INT/TERM cleanly', () => {
    const badPause = Bun.spawnSync(
      ['bash', resolve(ROOT, 'scripts/rn-bench-1000.sh'), 'android', 'dummy', '--target-pause', '5s'],
      { stdout: 'pipe', stderr: 'pipe' },
    );
    expect(badPause.exitCode).toBe(2);
    expect(badPause.stderr.toString()).toContain('--target-pause must be a non-negative integer');

    const badRounds = Bun.spawnSync(
      ['bash', resolve(ROOT, 'scripts/rn-bench-1000.sh'), 'android', 'dummy', '--rounds', '0'],
      { stdout: 'pipe', stderr: 'pipe' },
    );
    expect(badRounds.exitCode).toBe(2);
    expect(badRounds.stderr.toString()).toContain('--rounds must be a positive integer');

    const intCheck = Bun.spawnSync(
      [
        'bash',
        '-c',
        `set -euo pipefail
         count=0
         cleanup_on_exit() { count=$((count + 1)); echo "CLEANUP=$count"; }
         trap cleanup_on_exit EXIT
         trap 'exit 130' INT
         trap 'exit 143' TERM
         kill -INT $$
         echo "UNREACHABLE"`,
      ],
      { stdout: 'pipe', stderr: 'pipe' },
    );
    expect(intCheck.exitCode).toBe(130);
    expect(intCheck.stdout.toString().trim()).toBe('CLEANUP=1');

    const termCheck = Bun.spawnSync(
      [
        'bash',
        '-c',
        `set -euo pipefail
         count=0
         cleanup_on_exit() { count=$((count + 1)); echo "CLEANUP=$count"; }
         trap cleanup_on_exit EXIT
         trap 'exit 130' INT
         trap 'exit 143' TERM
         kill -TERM $$
         echo "UNREACHABLE"`,
      ],
      { stdout: 'pipe', stderr: 'pipe' },
    );
    expect(termCheck.exitCode).toBe(143);
    expect(termCheck.stdout.toString().trim()).toBe('CLEANUP=1');
  });
});

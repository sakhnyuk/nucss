import { describe, expect, test } from 'bun:test';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { runSmokeSuite, SmokeRecorder, type SmokeFatalSlot } from '../../apps/rn-bench-shared/smokeRunner';
import type { SmokeCaseResult, SmokeRunOutput, SmokeTarget } from '../../apps/rn-bench-shared/smokeTypes';
import {
  evaluateSmokeRuns,
  parseExpectations,
  parseMeta,
  parseSmokeRun,
  renderSmokeMarkdown,
} from './rn-smoke-report';

const SCRIPT = resolve(import.meta.dir, 'rn-smoke-report.ts');

function passCase(id: string): SmokeCaseResult {
  return {
    id,
    title: `case ${id}`,
    status: 'pass',
    durationMs: 12,
    checks: [{ name: 'width', ok: true, expected: 300, actual: 300 }],
    metrics: { 'mount.layoutCalls': 0, 'mount.ringOverflow': 0 },
  };
}

function run(target: SmokeTarget, cases: SmokeCaseResult[], fatal?: string): SmokeRunOutput {
  return {
    schema: 1,
    target,
    platform: 'ios',
    rnVersion: '0.88.2',
    pixelRatio: 3,
    window: { width: 402, height: 874 },
    durationMs: 900,
    cases,
    ...(fatal !== undefined ? { fatal } : {}),
  };
}

const EXPECT = parseExpectations(['rn-full:S1,S2', 'rn-lite:S7']);

describe('parse', () => {
  test('expectations merge per target', () => {
    const e = parseExpectations(['rn-full:S1, S2', 'rn-full:S3']);
    expect([...e.entries()]).toEqual([['rn-full', ['S1', 'S2', 'S3']]]);
  });

  test('malformed expectations and metadata throw', () => {
    expect(() => parseExpectations(['S1'])).toThrow();
    expect(() => parseExpectations(['rn-full:'])).toThrow();
    expect(() => parseMeta(['nokey'])).toThrow();
    expect(parseMeta(['commit=abc', 'title=x=y'])).toEqual({ commit: 'abc', title: 'x=y' });
  });

  test('a run file must be a schema-1 object', () => {
    expect(() => parseSmokeRun('[]')).toThrow();
    expect(() => parseSmokeRun('{"schema":2,"target":"rn-full","cases":[]}')).toThrow();
    expect(() => parseSmokeRun('{')).toThrow();
    expect(parseSmokeRun(JSON.stringify(run('rn-full', []))).target).toBe('rn-full');
  });

  test('a run file with a field missing or of another type is an error that names it', () => {
    const file = (edit: (r: Record<string, any>) => void): string => {
      const r = JSON.parse(JSON.stringify(run('rn-full', [passCase('S1')])));
      edit(r);
      return JSON.stringify(r);
    };
    expect(() => parseSmokeRun(file((r) => (r.fatal = null)))).toThrow('fatal is not a string');
    expect(() => parseSmokeRun(file((r) => (r.cases = [null])))).toThrow('cases[0] is not an object');
    expect(() => parseSmokeRun(file((r) => delete r.cases[0].id))).toThrow('cases[0] has no id');
    expect(() => parseSmokeRun(file((r) => delete r.cases[0].checks))).toThrow('case S1: checks is not an array');
    expect(() => parseSmokeRun(file((r) => (r.cases[0].status = 'ok')))).toThrow('case S1: status');
    expect(() => parseSmokeRun(file((r) => (r.cases[0].checks[0].ok = 'false')))).toThrow(
      'case S1: check width: ok is not a boolean',
    );
    expect(() => parseSmokeRun(file((r) => (r.cases[0].checks[0] = null)))).toThrow('case S1: checks[0] has no name');
    expect(() => parseSmokeRun(file((r) => (r.cases[0].error = 42)))).toThrow('case S1: error is not a string');
  });
});

describe('evaluate', () => {
  test('every expected case passing is PASS', () => {
    const report = evaluateSmokeRuns(
      [run('rn-full', [passCase('S1'), passCase('S2')]), run('rn-lite', [passCase('S7')])],
      EXPECT,
    );
    expect(report.ok).toBe(true);
    expect(report.rows.map((r) => `${r.target}/${r.id}/${r.status}`)).toEqual([
      'rn-full/S1/pass',
      'rn-full/S2/pass',
      'rn-lite/S7/pass',
    ]);
  });

  test('a failed check fails, and the detail names it', () => {
    const bad = passCase('S2');
    bad.status = 'fail';
    bad.checks.push({ name: 'grid: second column x', ok: false, expected: 154, actual: 150 });
    const report = evaluateSmokeRuns([run('rn-full', [passCase('S1'), bad]), run('rn-lite', [passCase('S7')])], EXPECT);
    expect(report.ok).toBe(false);
    const row = report.rows.find((r) => r.id === 'S2')!;
    expect(row.status).toBe('fail');
    expect(row.checks).toBe('1/2');
    expect(row.detail).toContain('grid: second column x: expected 154, got 150');
  });

  test('a case that threw fails with the first line of its error', () => {
    const bad = passCase('S1');
    bad.status = 'fail';
    bad.error = 'timed out after 3000 ms waiting for the layout of box\n    at waitUntil';
    const report = evaluateSmokeRuns([run('rn-full', [bad, passCase('S2')]), run('rn-lite', [passCase('S7')])], EXPECT);
    expect(report.ok).toBe(false);
    expect(report.rows[0]!.detail).toBe('timed out after 3000 ms waiting for the layout of box');
  });

  test('a case the app marked failed fails even with every check passing', () => {
    const bad = passCase('S1');
    bad.status = 'fail';
    const report = evaluateSmokeRuns([run('rn-full', [bad, passCase('S2')]), run('rn-lite', [passCase('S7')])], EXPECT);
    expect(report.ok).toBe(false);
  });

  test('a case with no checks fails', () => {
    const empty = passCase('S1');
    empty.checks = [];
    const report = evaluateSmokeRuns([run('rn-full', [empty, passCase('S2')]), run('rn-lite', [passCase('S7')])], EXPECT);
    expect(report.ok).toBe(false);
    expect(report.rows[0]!.detail).toBe('no checks ran');
  });

  test('a missing case and a missing target fail', () => {
    const report = evaluateSmokeRuns([run('rn-full', [passCase('S1')])], EXPECT);
    expect(report.ok).toBe(false);
    expect(report.rows.filter((r) => r.status === 'missing').map((r) => `${r.target}/${r.id}/${r.detail}`)).toEqual([
      'rn-full/S2/did not run',
      'rn-lite/S7/no run of this target',
    ]);
  });

  test('a fatal run fails even when its cases pass', () => {
    const report = evaluateSmokeRuns(
      [
        run('rn-full', [passCase('S1'), passCase('S2')], 'global.__nucRn is not installed\nstack'),
        run('rn-lite', [passCase('S7')]),
      ],
      EXPECT,
    );
    expect(report.ok).toBe(false);
    const fatal = report.rows.find((r) => r.status === 'fatal')!;
    expect(fatal.target).toBe('rn-full');
    expect(fatal.detail).toBe('global.__nucRn is not installed');
  });

  test('an unreadable result file fails', () => {
    const report = evaluateSmokeRuns(
      [run('rn-full', [passCase('S1'), passCase('S2')]), run('rn-lite', [passCase('S7')])],
      EXPECT,
      {},
      [{ file: 'full.json', error: 'no result file (the app did not finish)' }],
    );
    expect(report.ok).toBe(false);
    expect(report.rows[0]!.status).toBe('fatal');
  });

  test('a window that overflowed the metrics ring fails', () => {
    const over = passCase('S1');
    over.metrics['many.ringOverflow'] = 1;
    const report = evaluateSmokeRuns([run('rn-full', [over, passCase('S2')]), run('rn-lite', [passCase('S7')])], EXPECT);
    expect(report.ok).toBe(false);
    expect(report.rows[0]!.detail).toBe('metrics ring overflowed in many');
  });

  test('an unexpected case, a repeated case, and a repeated target fail', () => {
    expect(
      evaluateSmokeRuns([run('rn-full', [passCase('S1'), passCase('S2'), passCase('S9')]), run('rn-lite', [passCase('S7')])], EXPECT)
        .ok,
    ).toBe(false);
    expect(
      evaluateSmokeRuns([run('rn-full', [passCase('S1'), passCase('S2'), passCase('S2')]), run('rn-lite', [passCase('S7')])], EXPECT)
        .ok,
    ).toBe(false);
    expect(
      evaluateSmokeRuns(
        [run('rn-full', [passCase('S1'), passCase('S2')]), run('rn-full', [passCase('S1')]), run('rn-lite', [passCase('S7')])],
        EXPECT,
      ).ok,
    ).toBe(false);
  });

  test('a run of a target with no --expect fails', () => {
    const report = evaluateSmokeRuns(
      [run('rn-full', [passCase('S1')]), run('rn-lite', [passCase('S7')])],
      parseExpectations(['rn-full:S1']),
    );
    expect(report.ok).toBe(false);
    expect(report.rows.map((r) => `${r.target}/${r.id}/${r.status}/${r.detail}`)).toEqual([
      'rn-full/S1/pass/',
      'rn-lite/-/fatal/no --expect for this target',
    ]);
  });

  test('nothing to report is not a pass', () => {
    expect(evaluateSmokeRuns([], new Map()).ok).toBe(false);
  });
});

describe('markdown', () => {
  test('golden', () => {
    const bad = passCase('S2');
    bad.status = 'fail';
    bad.checks.push({ name: 'a | b', ok: false, expected: 1, actual: 2 });
    const report = evaluateSmokeRuns([run('rn-full', [passCase('S1'), bad])], parseExpectations(['rn-full:S1,S2,S3']), {
      title: 'iOS smoke',
      commit: 'abc123',
    });
    expect(renderSmokeMarkdown(report)).toBe(
      [
        '### iOS smoke: FAIL',
        '',
        '- commit: abc123',
        '- rn-full: ios, React Native 0.88.2, pixel ratio 3, 900 ms',
        '',
        '| Target | Case | Result | Checks | Time | Detail |',
        '|---|---|---|---|---|---|',
        '| rn-full | S1 | PASS | 1/1 | 12 ms |  |',
        '| rn-full | S2 | FAIL | 1/2 | 12 ms | a \\| b: expected 1, got 2 |',
        '| rn-full | S3 | MISSING | - | - | did not run |',
        '',
      ].join('\n'),
    );
  });
});

describe('cli', () => {
  test('exit code, stdout, the step summary, and a missing file', () => {
    const dir = mkdtempSync(join(tmpdir(), 'rn-smoke-report-'));
    try {
      const full = join(dir, 'full.json');
      const summary = join(dir, 'summary.md');
      writeFileSync(full, JSON.stringify(run('rn-full', [passCase('S1'), passCase('S2')])));
      const env = { ...process.env, GITHUB_STEP_SUMMARY: summary };
      const ok = Bun.spawnSync(['bun', SCRIPT, full, '--expect', 'rn-full:S1,S2'], { env });
      expect(ok.exitCode).toBe(0);
      expect(ok.stdout.toString()).toContain(': PASS');
      expect(readFileSync(summary, 'utf8')).toContain('| rn-full | S2 | PASS |');

      const missing = Bun.spawnSync(['bun', SCRIPT, full, join(dir, 'lite.json'), '--expect', 'rn-full:S1,S2'], {
        env,
      });
      expect(missing.exitCode).toBe(1);
      expect(missing.stdout.toString()).toContain('no result file');

      // A file the app could not have written is a FATAL row and exit 1, not an exception.
      const broken = join(dir, 'broken.json');
      writeFileSync(broken, JSON.stringify({ ...run('rn-full', [passCase('S1')]), fatal: null }));
      const bad = Bun.spawnSync(['bun', SCRIPT, broken, '--expect', 'rn-full:S1'], { env });
      expect(bad.exitCode).toBe(1);
      expect(bad.stdout.toString()).toContain(`| - | - | FATAL | - | - | ${broken}: fatal is not a string |`);
      expect(bad.stderr.toString()).toBe('');

      // An argument it does not understand: one line on stderr and exit 2.
      const usage = Bun.spawnSync(['bun', SCRIPT, full, '--expect', 'S1'], { env });
      expect(usage.exitCode).toBe(2);
      expect(usage.stderr.toString()).toBe('rn-smoke-report: --expect S1: expected <target>:<id>[,<id>...]\n');
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
});

describe('runner', () => {
  test('measured Yoga leaves cover both edges at fractional scale without relaxing other frames', () => {
    const rec = new SmokeRecorder(2.625);
    // A 44 dp icon spans 115.5 px. Its left edge can start at 0 or 0.75 px within a pixel.
    for (const px of [116, 117]) expect(rec.yogaMeasuredSize('width', px / 2.625, 44)).toBe(true);
    for (const px of [115, 116.5, 118]) expect(rec.yogaMeasuredSize('width', px / 2.625, 44)).toBe(false);
    expect(rec.yogaMeasuredSize('height', 52.57143020629883, 52)).toBe(true);
    expect(rec.yogaMeasuredSize('width', 72, 44)).toBe(false);
    expect(rec.px('ordinary frame', 117 / 2.625, 44)).toBe(false);
    expect(rec.yogaMeasuredSize('whole', 32, 32)).toBe(true);
    expect(rec.yogaMeasuredSize('whole', 85 / 2.625, 32)).toBe(false);
  });

  const environment = { platform: 'ios', rnVersion: '0.88.2', pixelRatio: 3, window: { width: 402, height: 874 } };

  function suite(fatal: SmokeFatalSlot, during: () => void) {
    return runSmokeSuite<null>({
      target: 'rn-full',
      cases: [
        {
          id: 'S1',
          title: 'one',
          async run(_ctx, rec) {
            during();
            rec.check('fine', true, 1, 1);
          },
        },
      ],
      config: { resultFile: 'unused.json', only: '' },
      environment,
      native: {
        writeResult: async (name) => name,
        logLine: () => {},
        probeView: async () => ({ mounted: false }),
      },
      fatal,
      beginCase: async () => null,
      endCase: async () => {},
    });
  }

  test('an error no case caught is in the result, and fails it although every case passed', async () => {
    const fatal: SmokeFatalSlot = {};
    const output = await suite(fatal, () => {
      fatal.text = 'TypeError: x is undefined\n    at render';
    });
    expect(output.cases.map((c) => c.status)).toEqual(['pass']);
    expect(output.fatal).toBe('TypeError: x is undefined\n    at render');
    const report = evaluateSmokeRuns([output], parseExpectations(['rn-full:S1']));
    expect(report.ok).toBe(false);
    expect(report.rows.find((r) => r.status === 'fatal')!.detail).toBe('TypeError: x is undefined');
  });

  test('a run with no such error has no fatal field', async () => {
    const output = await suite({}, () => {});
    expect('fatal' in output).toBe(false);
    expect(evaluateSmokeRuns([output], parseExpectations(['rn-full:S1'])).ok).toBe(true);
  });
});

describe('platform smoke coverage', () => {
  function selected(target: 'full' | 'lite', platform: string, only = '') {
    const result = Bun.spawnSync(['bash', '-c', 'source "$1"; ONLY="$4"; rn_selected_cases "$2" "$3"',
      'bash', join(import.meta.dir, 'rn-common.sh'), target, platform, only]);
    expect(result.exitCode).toBe(0);
    return result.stdout.toString().trim().split(',').filter(Boolean);
  }

  for (const [target, platform, required] of [
    ['full', 'android', ['S8', 'S9']],
    ['full', 'ios', ['S8', 'S9']],
    ['lite', 'android', ['S7f', 'S7g']],
  ] as const) {
    test(`${target} on ${platform} requires each new case even if the app drops one`, () => {
      const ids = selected(target, platform);
      const profile = `rn-${target}` as const;
      const expected = parseExpectations([profile + ':' + ids.join(',')]);
      for (const id of required) {
        expect(selected(target, platform, id)).toEqual([id]);
        const cases = ids.filter((other) => other !== id).map(passCase);
        const report = evaluateSmokeRuns([{ ...run(profile, cases), platform }], expected);
        expect(report.ok).toBe(false);
        expect(report.rows.find((r) => r.id === id)?.status).toBe('missing');
      }
    });
  }

  test('iOS Lite does not require Android window capture', () => {
    expect(selected('lite', 'ios')).toEqual(['S7a', 'S7b', 'S7c', 'S7d']);
  });
});

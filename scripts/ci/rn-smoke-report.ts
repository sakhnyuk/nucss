#!/usr/bin/env bun
// Reads the JSON the React Native Fabric runtime smoke writes (apps/rn-bench-shared/smokeRunner.ts)
// and decides PASS or FAIL: every expected case ran and passed, and no run reported a fatal error.
// Prints a Markdown table, appends it to $GITHUB_STEP_SUMMARY when set, and exits 1 on FAIL.
//
// Usage:
//   bun scripts/ci/rn-smoke-report.ts <result.json>... \
//     --expect <target>:<id>[,<id>...]... [--meta <key>=<value>]... [--markdown <out.md>]
//
// `--expect rn-full:S1,S2` requires that the run of target rn-full holds cases S1 and S2. A target
// that is expected but has no run fails, and so does a run of a target with no --expect. A result
// file that is not what the app writes (fields missing or of another type) fails as FATAL; an
// argument that is not understood exits 2.

import { appendFileSync, existsSync, readFileSync, writeFileSync } from 'node:fs';
import { parseArgs } from 'node:util';
import type { SmokeCaseResult, SmokeRunOutput } from '../../apps/rn-bench-shared/smokeTypes';

export type SmokeExpectations = Map<string, string[]>;

/** One row of the report: a case, or a problem that is not a case (a fatal error, a missing run). */
export interface SmokeReportRow {
  target: string;
  id: string;
  status: 'pass' | 'fail' | 'missing' | 'fatal' | 'unexpected';
  checks: string;
  durationMs: number | null;
  detail: string;
}

export interface SmokeReport {
  ok: boolean;
  metadata: Record<string, string>;
  runs: Array<{ target: string; platform: string; rnVersion: string; pixelRatio: number; durationMs: number }>;
  rows: SmokeReportRow[];
}

/** The input a run file failed to give (unreadable, not JSON, wrong schema). */
export interface SmokeLoadError {
  file: string;
  error: string;
}

export function parseExpectations(values: readonly string[]): SmokeExpectations {
  const out: SmokeExpectations = new Map();
  for (const value of values) {
    const colon = value.indexOf(':');
    if (colon <= 0) throw new Error(`--expect ${value}: expected <target>:<id>[,<id>...]`);
    const target = value.slice(0, colon);
    const ids = value
      .slice(colon + 1)
      .split(',')
      .map((s) => s.trim())
      .filter((s) => s.length > 0);
    if (ids.length === 0) throw new Error(`--expect ${value}: no case ids`);
    out.set(target, [...(out.get(target) ?? []), ...ids]);
  }
  return out;
}

export function parseMeta(values: readonly string[]): Record<string, string> {
  const out: Record<string, string> = {};
  for (const value of values) {
    const eq = value.indexOf('=');
    if (eq <= 0) throw new Error(`--meta ${value}: expected <key>=<value>`);
    out[value.slice(0, eq)] = value.slice(eq + 1);
  }
  return out;
}

function isObject(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

/** Checks one case of a run file; the error names the case and the field. */
function checkCase(value: unknown, index: number): void {
  const where = `cases[${index}]`;
  if (!isObject(value)) throw new Error(`${where} is not an object`);
  if (typeof value.id !== 'string' || value.id === '') throw new Error(`${where} has no id`);
  const at = `case ${value.id}`;
  if (value.status !== 'pass' && value.status !== 'fail') throw new Error(`${at}: status is not "pass" or "fail"`);
  if (typeof value.durationMs !== 'number') throw new Error(`${at}: durationMs is not a number`);
  if (!Array.isArray(value.checks)) throw new Error(`${at}: checks is not an array`);
  value.checks.forEach((k: unknown, i: number) => {
    if (!isObject(k) || typeof k.name !== 'string') throw new Error(`${at}: checks[${i}] has no name`);
    if (typeof k.ok !== 'boolean') throw new Error(`${at}: check ${k.name}: ok is not a boolean`);
  });
  if (value.metrics !== undefined && !isObject(value.metrics)) throw new Error(`${at}: metrics is not an object`);
  if (value.error !== undefined && typeof value.error !== 'string') throw new Error(`${at}: error is not a string`);
}

/** Parses one result file; anything but a schema-1 run as the app writes it is an error. */
export function parseSmokeRun(text: string): SmokeRunOutput {
  const data: unknown = JSON.parse(text);
  if (!isObject(data)) throw new Error('not a JSON object');
  if (data.schema !== 1) throw new Error(`unknown schema ${String(data.schema)}`);
  if (typeof data.target !== 'string' || data.target === '') throw new Error('no target');
  if (data.fatal !== undefined && typeof data.fatal !== 'string') throw new Error('fatal is not a string');
  if (!Array.isArray(data.cases)) throw new Error('no cases');
  data.cases.forEach(checkCase);
  return data as unknown as SmokeRunOutput;
}

function firstLine(text: string): string {
  return text.split('\n')[0]!.trim();
}

function failedChecks(c: SmokeCaseResult): string {
  const failed = c.checks.filter((k) => k.ok !== true);
  const parts = failed
    .slice(0, 3)
    .map((k) => `${k.name}: expected ${JSON.stringify(k.expected)}, got ${JSON.stringify(k.actual)}`);
  if (failed.length > 3) parts.push(`${failed.length - 3} more`);
  return parts.join('; ');
}

export function evaluateSmokeRuns(
  runs: readonly SmokeRunOutput[],
  expect: SmokeExpectations,
  metadata: Record<string, string> = {},
  loadErrors: readonly SmokeLoadError[] = [],
): SmokeReport {
  const rows: SmokeReportRow[] = [];
  for (const e of loadErrors) {
    rows.push({ target: '-', id: '-', status: 'fatal', checks: '-', durationMs: null, detail: `${e.file}: ${e.error}` });
  }
  const seenTargets = new Set<string>();
  for (const run of runs) {
    if (seenTargets.has(run.target)) {
      rows.push({
        target: run.target,
        id: '-',
        status: 'fatal',
        checks: '-',
        durationMs: null,
        detail: 'more than one run of this target',
      });
      continue;
    }
    seenTargets.add(run.target);
    if (run.fatal !== undefined) {
      rows.push({
        target: run.target,
        id: '-',
        status: 'fatal',
        checks: '-',
        durationMs: null,
        detail: firstLine(run.fatal),
      });
    }
    const expected = expect.get(run.target);
    if (expected === undefined) {
      rows.push({
        target: run.target,
        id: '-',
        status: 'fatal',
        checks: '-',
        durationMs: null,
        detail: 'no --expect for this target',
      });
      continue;
    }
    const byId = new Map<string, SmokeCaseResult>();
    for (const c of run.cases) {
      if (byId.has(c.id)) {
        rows.push({ target: run.target, id: c.id, status: 'fatal', checks: '-', durationMs: null, detail: 'case ran twice' });
        continue;
      }
      byId.set(c.id, c);
      const passed = c.checks.filter((k) => k.ok === true).length;
      // A window that held more commits than the metrics ring keeps summed only part of them.
      const overflowed = Object.entries(c.metrics ?? {})
        .filter(([k, v]) => k.endsWith('.ringOverflow') && v !== 0)
        .map(([k]) => k.slice(0, -'.ringOverflow'.length));
      let detail = '';
      if (c.error !== undefined) detail = firstLine(c.error);
      else if (passed < c.checks.length) detail = failedChecks(c);
      else if (c.status !== 'pass') detail = `the app reported ${String(c.status)}`;
      else if (c.checks.length === 0) detail = 'no checks ran';
      else if (overflowed.length > 0) detail = `metrics ring overflowed in ${overflowed.join(', ')}`;
      const ok = detail === '';
      const known = expected.includes(c.id);
      if (!known) detail = detail === '' ? 'not expected' : `not expected; ${detail}`;
      rows.push({
        target: run.target,
        id: c.id,
        status: !ok ? 'fail' : known ? 'pass' : 'unexpected',
        checks: `${passed}/${c.checks.length}`,
        durationMs: c.durationMs,
        detail,
      });
    }
    for (const id of expected) {
      if (!byId.has(id)) {
        rows.push({ target: run.target, id, status: 'missing', checks: '-', durationMs: null, detail: 'did not run' });
      }
    }
  }
  for (const [target, ids] of expect) {
    if (seenTargets.has(target)) continue;
    for (const id of ids) {
      rows.push({ target, id, status: 'missing', checks: '-', durationMs: null, detail: 'no run of this target' });
    }
  }
  return {
    ok: rows.length > 0 && rows.every((r) => r.status === 'pass'),
    metadata,
    runs: runs.map((r) => ({
      target: r.target,
      platform: r.platform,
      rnVersion: r.rnVersion,
      pixelRatio: r.pixelRatio,
      durationMs: r.durationMs,
    })),
    rows,
  };
}

function cell(text: string): string {
  return text.replace(/\|/g, '\\|').replace(/\n/g, ' ');
}

const STATUS_LABEL: Record<SmokeReportRow['status'], string> = {
  pass: 'PASS',
  fail: 'FAIL',
  missing: 'MISSING',
  fatal: 'FATAL',
  unexpected: 'UNEXPECTED',
};

export function renderSmokeMarkdown(report: SmokeReport): string {
  const lines: string[] = [];
  const title = report.metadata.title ?? 'React Native runtime smoke';
  lines.push(`### ${title}: ${report.ok ? 'PASS' : 'FAIL'}`, '');
  const meta = Object.entries(report.metadata).filter(([k]) => k !== 'title');
  for (const run of report.runs) {
    meta.push([
      run.target,
      `${run.platform}, React Native ${run.rnVersion}, pixel ratio ${run.pixelRatio}, ${run.durationMs} ms`,
    ]);
  }
  for (const [k, v] of meta) lines.push(`- ${cell(k)}: ${cell(v)}`);
  if (meta.length > 0) lines.push('');
  lines.push('| Target | Case | Result | Checks | Time | Detail |', '|---|---|---|---|---|---|');
  for (const r of report.rows) {
    lines.push(
      `| ${cell(r.target)} | ${cell(r.id)} | ${STATUS_LABEL[r.status]} | ${r.checks} | ${
        r.durationMs === null ? '-' : `${r.durationMs} ms`
      } | ${cell(r.detail)} |`,
    );
  }
  if (report.rows.length === 0) lines.push('| - | - | FAIL | - | - | no runs and no expectations |');
  lines.push('');
  return lines.join('\n');
}

function main(argv: string[]): number {
  const { values, positionals } = parseArgs({
    args: argv,
    allowPositionals: true,
    options: {
      expect: { type: 'string', multiple: true },
      meta: { type: 'string', multiple: true },
      markdown: { type: 'string' },
    },
  });
  const expect = parseExpectations(values.expect ?? []);
  const metadata = parseMeta(values.meta ?? []);
  const runs: SmokeRunOutput[] = [];
  const loadErrors: SmokeLoadError[] = [];
  for (const file of positionals) {
    if (!existsSync(file)) {
      loadErrors.push({ file, error: 'no result file (the app did not finish)' });
      continue;
    }
    try {
      runs.push(parseSmokeRun(readFileSync(file, 'utf8')));
    } catch (err) {
      loadErrors.push({ file, error: err instanceof Error ? err.message : String(err) });
    }
  }
  const report = evaluateSmokeRuns(runs, expect, metadata, loadErrors);
  const markdown = renderSmokeMarkdown(report);
  process.stdout.write(markdown);
  if (values.markdown !== undefined) writeFileSync(values.markdown, markdown);
  const summary = process.env.GITHUB_STEP_SUMMARY;
  if (summary !== undefined && summary !== '') appendFileSync(summary, `${markdown}\n`);
  return report.ok ? 0 : 1;
}

if (import.meta.main) {
  let code: number;
  try {
    code = main(process.argv.slice(2));
  } catch (err) {
    process.stderr.write(`rn-smoke-report: ${err instanceof Error ? err.message : String(err)}\n`);
    code = 2;
  }
  process.exit(code);
}

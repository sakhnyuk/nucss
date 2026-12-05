#!/usr/bin/env bun
// nuc-bench's app run (scripts/nuc-bench app-ios, app-android): the samples the bench app's bench wrote (BenchScreen, launched
// with -NucBench) as a nuc-bench run file, so `nuc-bench compare` reads two app runs as it reads two engine runs, and
// a table of them.
//
//   bun conformance/bench/app-run.ts <nuc-bench-app.json> --mode app-ios-simulator [--json out.json] [--machine text]
//     [--repository sha]   the commit the app was built from, when it is not this checkout's HEAD (a saved APK)
import { readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { parseArgs } from 'node:util'

const { values, positionals } = parseArgs({
  allowPositionals: true,
  options: {
    mode: { type: 'string', default: 'app' },
    json: { type: 'string' },
    machine: { type: 'string', default: '' },
    repository: { type: 'string' },
  },
})
if (positionals.length !== 1) {
  console.error('usage: bun app-run.ts <nuc-bench-app.json> --mode <mode> [--json out.json] [--machine text]')
  process.exit(2)
}
const ROOT = resolve(import.meta.dir, '../..')
const app = JSON.parse(readFileSync(positionals[0], 'utf8')) as {
  label: string
  results: { cards: number; variant: string; samples: Record<string, number[]> }[]
}
const git = (args: string[]) => Bun.spawnSync(['git', ...args]).stdout.toString().trim()
const scenarios = app.results.map((r) => ({
  name: `app/${r.variant}/${r.cards}`,
  group: 'app',
  source: 'golden',
  nodes: 0,
  correctness: { checked: 0, ok: 0, known: 0, fixed: 0, changed: 0, regressed: 0, golden_exact: 0, differences: [] },
  timings: Object.entries(r.samples).map(([op, ms]) => ({ op, samples_ns: ms.map((x) => Math.round(x * 1e6)) })),
}))
const reps = Math.max(0, ...app.results.flatMap((r) => Object.values(r.samples).map((s) => s.length)))
const run = {
  format: 1,
  mode: values.mode,
  reps,
  trace: false,
  repository: values.repository ?? git(['-C', ROOT, 'rev-parse', 'HEAD']),
  dirty: values.repository === undefined && git(['-C', ROOT, 'status', '--porcelain', '--', 'crates', 'packages', 'example']).length > 0,
  nitro_ui: git(['-C', resolve(ROOT, 'third_party/nitro-ui'), 'rev-parse', 'HEAD']),
  rustc: '',
  machine: values.machine,
  date: new Date().toISOString(),
  lock_seen: false,
  load: [0, 0],
  fixtures: [],
  scenarios,
}
if (values.json !== undefined) writeFileSync(values.json, JSON.stringify(run))

const median = (xs: number[]) => {
  const s = [...xs].sort((a, b) => a - b)
  return s[Math.floor(s.length / 2)] ?? NaN
}
const q = (xs: number[], p: number) => {
  const s = [...xs].sort((a, b) => a - b)
  return s[Math.min(s.length - 1, Math.round((s.length - 1) * p))] ?? NaN
}
console.log(`\n## ${values.mode}: ${app.label}, ${reps} runs, ms (render to layout effect: React, NitroUI, the engine, the platform's views)\n`)
for (const r of app.results) {
  console.log(`### ${r.cards} cards, ${r.variant}\n`)
  console.log('| step | median | p10–p90 |')
  console.log('|---|---:|---:|')
  for (const [op, ms] of Object.entries(r.samples)) console.log(`| ${op} | ${median(ms).toFixed(1)} | ${q(ms, 0.1).toFixed(1)}–${q(ms, 0.9).toFixed(1)} |`)
  console.log()
}

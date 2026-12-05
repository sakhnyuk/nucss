#!/usr/bin/env bun
// nuc-bench's paint values check: the paint the engine sent in a nuc-bench run (its --json), as values
// (css/paint-dump.ts, css/values.ts `fromEngine`), against what the fixtures expect (Chrome's values, css/values.ts
// `fromBrowser`, saved by export.ts) and against the engine's own at export. The same five verdicts as the frames
// (crates/nuc-bench/src/run.rs): ok, known difference, fixed, changed, regressed. Exit 1 on changed or regressed.
//
//   bun conformance/bench/check-values.ts <run.json>
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { enginePaint } from '../css/paint-dump'
import { differences, fromEngine, show, type Values } from '../css/values'

const run = process.argv[2]
if (run === undefined) {
  console.error('usage: bun check-values.ts <nuc-bench run.json>')
  process.exit(2)
}
const FIXTURE = resolve(import.meta.dir, 'fixtures/tailwind.json')

interface Paint {
  label: string
  size: [number, number]
  buffers: string[]
}
const outcomes = (JSON.parse(readFileSync(run, 'utf8')) as { scenarios: { name: string; paint?: Paint[]; skipped?: string }[] }).scenarios
const fixtures = (JSON.parse(readFileSync(FIXTURE, 'utf8')) as {
  scenarios: { name: string; values?: [string, number, boolean, Values | null, Values][] }[]
}).scenarios

type Verdict = 'ok' | 'known' | 'fixed' | 'changed' | 'regressed'
const differs = (expected: Values, actual: Values) => differences(expected, actual).filter((d) => d.verdict === 'differs')

// Every buffer of every checked node, through nuc-paint-dump at once.
const buffers: { id: string; bytes: Uint8Array }[] = []
for (const o of outcomes) {
  for (const p of o.paint ?? []) {
    for (const hex of p.buffers) buffers.push({ id: `${o.name}\u0000${p.label}`, bytes: Buffer.from(hex, 'hex') })
  }
}
const dumped = buffers.length > 0 ? enginePaint(buffers) : {}

const counts: Record<Verdict, number> = { ok: 0, known: 0, fixed: 0, changed: 0, regressed: 0 }
const notes: string[] = []
let nodes = 0
for (const o of outcomes) {
  const f = fixtures.find((s) => s.name === o.name)
  if (f?.values === undefined || o.skipped !== undefined) continue
  const paint = new Map((o.paint ?? []).map((p) => [p.label, p]))
  for (const [label, , text, expected, golden] of f.values) {
    const p = paint.get(label)
    const size = { width: p?.size[0] ?? 0, height: p?.size[1] ?? 0 }
    const actual = fromEngine(dumped[`${o.name}\u0000${label}`] ?? {}, text, size)
    nodes++
    const asGolden = differs(golden, actual).length === 0 && differs(actual, golden).length === 0
    let v: Verdict
    if (expected === null) v = asGolden ? 'ok' : 'regressed'
    else {
      const now = differs(expected, actual)
      const then = differs(expected, golden).length === 0
      v = then ? (now.length === 0 ? 'ok' : 'regressed') : now.length === 0 ? 'fixed' : asGolden ? 'known' : 'changed'
      if (v !== 'ok' && v !== 'known' && notes.length < 10) {
        const d = now[0] ?? differs(golden, actual)[0]
        notes.push(`- ${o.name} ${label}: **${v}**${d ? ` — ${d.property}: expected ${show(d.expected)}, engine ${show(d.actual)}` : ''}`)
      }
    }
    counts[v]++
  }
}
console.log(`\n## Paint values (Chrome's, saved; css/values.ts)\n`)
console.log('| nodes | ok | known difference | fixed | changed | regressed |')
console.log('|---:|---:|---:|---:|---:|---:|')
console.log(`| ${nodes} | ${counts.ok} | ${counts.known} | ${counts.fixed} | ${counts.changed} | ${counts.regressed} |`)
if (notes.length > 0) console.log(`\n${notes.join('\n')}`)
process.exit(counts.changed + counts.regressed > 0 ? 1 : 0)

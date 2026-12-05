#!/usr/bin/env bun
// The hottest functions of a Time Profiler recording (scripts/nuc-bench profile): `xcrun xctrace export` of the
// `time-profile` table in, two tables out — by self time (the sampled frame itself) and by inclusive time (anywhere on
// the stack, once per sample). Rust names are demangled by `nuc-bench demangle`, others by c++filt.
//
//   bun conformance/bench/profile.ts <samples.xml> [--top 25]
import { readFileSync } from 'node:fs'
import { parseArgs } from 'node:util'

const { values, positionals } = parseArgs({ allowPositionals: true, options: { top: { type: 'string', default: '25' } } })
if (positionals.length !== 1) {
  console.error('usage: bun profile.ts <samples.xml> [--top 25]')
  process.exit(2)
}
const xml = readFileSync(positionals[0], 'utf8')
const top = Number(values.top)

// Frames and backtraces are written in full once (`id=`) and referred to after (`ref=`).
const frames = new Map<string, string>()
const backtraces = new Map<string, string[]>()
const samples: string[][] = []
const unescape = (s: string) => s.replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&apos;/g, "'").replace(/&amp;/g, '&')
for (const row of xml.split('<row>').slice(1)) {
  const bt = /<tagged-backtrace (id|ref)="(\d+)"/.exec(row)
  if (bt === null) continue
  if (bt[1] === 'ref') {
    const stack = backtraces.get(bt[2])
    if (stack) samples.push(stack)
    continue
  }
  const stack: string[] = []
  for (const f of row.matchAll(/<frame (?:id="(\d+)" name="([^"]*)"|ref="(\d+)")/g)) {
    if (f[1] !== undefined) {
      frames.set(f[1], unescape(f[2]))
      stack.push(f[1])
    } else stack.push(f[3])
  }
  backtraces.set(bt[2], stack)
  samples.push(stack)
}

// Demangle every distinct name once.
const ids = [...frames.keys()]
const NUC_BENCH = new URL('../../target/release/nuc-bench', import.meta.url).pathname
const demangle = (program: string[]) => {
  const run = Bun.spawnSync(program, { stdin: Buffer.from(ids.map((id) => frames.get(id)).join('\n') + '\n'), stdout: 'pipe' })
  return run.exitCode === 0 ? run.stdout.toString().split('\n') : []
}
const rust = demangle([NUC_BENCH, 'demangle'])
const cxx = demangle(['c++filt'])
const names = new Map(
  ids.map((id, i) => {
    const raw = frames.get(id)!
    return [id, (raw.startsWith('_R') || raw.startsWith('__R') ? rust[i] : cxx[i]) ?? raw]
  }),
)

const self = new Map<string, number>()
const inclusive = new Map<string, number>()
for (const stack of samples) {
  if (stack.length === 0) continue
  const leaf = names.get(stack[0]) ?? '?'
  self.set(leaf, (self.get(leaf) ?? 0) + 1)
  for (const n of new Set(stack.map((id) => names.get(id) ?? '?'))) inclusive.set(n, (inclusive.get(n) ?? 0) + 1)
}
const table = (title: string, m: Map<string, number>) => {
  console.log(`\n### ${title} (${samples.length} samples, 1 ms each)\n`)
  console.log('| function | samples | share |')
  console.log('|---|---:|---:|')
  for (const [name, n] of [...m].sort((a, b) => b[1] - a[1]).slice(0, top)) {
    const short = name.length > 140 ? `${name.slice(0, 137)}…` : name
    console.log(`| \`${short.replace(/\|/g, '\\|')}\` | ${n} | ${((100 * n) / samples.length).toFixed(1)} % |`)
  }
}
table('Self time', self)
table('Inclusive time', inclusive)

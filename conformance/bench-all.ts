#!/usr/bin/env bun
// Runs bench.ts for Yoga, Starlight and nucss (its `layout` prop path and its CSS path), each provider in its
// own process, and prints one table per tree size. `bun bench-all.ts [--cards 100,1000] [--runs 15] [--native]`:
// with --native, build/bench-native (native/bench.c: the same tree and text measure in C, no JS) instead.
import { resolve } from 'node:path'
import { parseArgs } from 'node:util'

const { values } = parseArgs({
  options: {
    cards: { type: 'string', default: '100,1000' },
    runs: { type: 'string', default: '15' },
    native: { type: 'boolean', default: false },
  },
})
const B = (p: string) => resolve(import.meta.dir, `build/libprovider-${p}.dylib`)
const configs = [
  { name: 'Yoga (layout prop)', provider: 'yoga', mode: 'props' },
  { name: 'Starlight (layout prop)', provider: 'starlight', mode: 'props' },
  { name: 'nucss (layout prop)', provider: 'css', mode: 'props' },
  { name: 'nucss (CSS classes)', provider: 'css', mode: 'css' },
]
const runs: { name: string; results: Record<string, Record<string, number>> }[] = []
for (const c of configs) {
  if (values.native) {
    const results: Record<string, Record<string, number>> = {}
    for (const cards of values.cards!.split(',')) {
      const args = [resolve(import.meta.dir, 'build/bench-native'), B(c.provider), c.mode, cards, values.runs!]
      if (c.mode === 'css') args.push(resolve(import.meta.dir, 'build/bench/bench.bin'))
      const r = Bun.spawnSync(args, { stdout: 'pipe', stderr: 'pipe' })
      if (r.exitCode !== 0) throw new Error(`${c.name}: ${r.stderr.toString()} (run bun bench.ts --mode css once first)`)
      results[cards] = JSON.parse(r.stdout.toString())
    }
    runs.push({ name: c.name, results })
    continue
  }
  const r = Bun.spawnSync(
    ['bun', resolve(import.meta.dir, 'bench.ts'), '--provider', B(c.provider), '--mode', c.mode, '--cards', values.cards!, '--runs', values.runs!],
    { stdout: 'pipe', stderr: 'pipe' },
  )
  if (r.exitCode !== 0) throw new Error(`${c.name}: ${r.stderr.toString()}`)
  const out = r.stdout.toString().trim().split('\n').pop()!
  runs.push({ name: c.name, results: JSON.parse(out).results })
}
const fmt = (k: string, v: number | undefined) =>
  v === undefined ? '—' : k.startsWith('measure') || k === 'nodes' ? String(v) : v < 0.01 ? v.toFixed(4) : v.toFixed(3)
for (const cards of values.cards!.split(',')) {
  const keys = [...new Set(runs.flatMap((r) => Object.keys(r.results[cards] ?? {})))]
  console.log(`\n${cards} cards (${runs[0].results[cards].nodes} nodes), ms (median of ${values.runs} runs)\n`)
  console.log(`| | ${runs.map((r) => r.name).join(' | ')} |`)
  console.log(`|---|${runs.map(() => '---').join('|')}|`)
  for (const k of keys.filter((k) => k !== 'nodes')) {
    console.log(`| ${k} | ${runs.map((r) => fmt(k, r.results[cards]?.[k])).join(' | ')} |`)
  }
}

#!/usr/bin/env bun
// Runs every scenario on N layout provider dylibs and compares visible frames and insets pairwise.
//
//   bun compare.ts [--tolerance 0.001] [--scale 1[,3]] [--filter <substring>] [--details]
//                  [name=]path/to/libprovider-a.dylib [name=]path/to/libprovider-b.dylib ...
//
// With no provider arguments it uses build/libprovider-yoga.dylib and build/libprovider-starlight.dylib.
// Each provider runs in its own `bun run.ts` process. Prints a Markdown table (scenario × provider pair) and
// writes build/report.json.
import { mkdirSync } from 'node:fs'
import { basename, resolve } from 'node:path'
import { parseArgs } from 'node:util'
import type { Frame, Insets, ProviderRun, ScenarioResult } from './lib/types'
import { allScenarios } from './scenarios'

const HERE = import.meta.dir

interface Difference {
  pass: string
  id: string
  field: 'visible' | 'insets' | 'presence'
  a: Frame | Insets | null
  b: Frame | Insets | null
  delta: number
}

interface PairResult {
  scenario: string
  a: string
  b: string
  status: 'identical' | 'differs' | 'deliveries differ' | 'error'
  maxDelta: number
  differingNodes: number
  first?: Difference
  deliveryNote?: string
  error?: string
}

function quadDelta(a: readonly number[] | null, b: readonly number[] | null): number {
  if (a === null && b === null) return 0
  if (a === null || b === null) return Infinity
  let max = 0
  for (let i = 0; i < 4; i++) {
    if (Number.isNaN(a[i]) && Number.isNaN(b[i])) continue
    const d = Math.abs(a[i] - b[i])
    max = Math.max(max, Number.isNaN(d) ? Infinity : d)
  }
  return max
}

function compareScenario(a: ScenarioResult, b: ScenarioResult, nameA: string, nameB: string, tolerance: number): PairResult {
  const base = { scenario: a.name, a: nameA, b: nameB, maxDelta: 0, differingNodes: 0 }
  if (a.error || b.error) {
    return { ...base, status: 'error', error: [a.error && `${nameA}: ${a.error}`, b.error && `${nameB}: ${b.error}`].filter(Boolean).join('; ') }
  }
  let first: Difference | undefined
  let maxDelta = 0
  const differing = new Set<string>()
  const deliveryNotes: string[] = []
  for (let p = 0; p < Math.max(a.passes.length, b.passes.length); p++) {
    const pa = a.passes[p]
    const pb = b.passes[p]
    if (!pa || !pb) return { ...base, status: 'error', error: `pass count ${a.passes.length} vs ${b.passes.length}` }
    const ids = new Set([...Object.keys(pa.nodes), ...Object.keys(pb.nodes)])
    for (const id of ids) {
      const na = pa.nodes[id]
      const nb = pb.nodes[id]
      const checks: [Difference['field'], Frame | Insets | null, Frame | Insets | null][] =
        na && nb
          ? [
              ['visible', na.visible, nb.visible],
              ['insets', na.insets, nb.insets],
            ]
          : [['presence', na?.visible ?? null, nb?.visible ?? null]]
      for (const [field, va, vb] of checks) {
        const delta = field === 'presence' ? Infinity : quadDelta(va, vb)
        if (delta > tolerance) {
          differing.add(`${p}:${id}`)
          maxDelta = Math.max(maxDelta, delta)
          first ??= { pass: pa.label, id, field, a: va, b: vb, delta }
        }
      }
    }
    const da = pa.deliveries.map((d) => d.id).sort().join(',')
    const db = pb.deliveries.map((d) => d.id).sort().join(',')
    if (da !== db) deliveryNotes.push(`${pa.label}: ${pa.deliveries.length} vs ${pb.deliveries.length} frames delivered`)
  }
  const deliveryNote = deliveryNotes.length ? deliveryNotes.join('; ') : undefined
  const status = differing.size ? 'differs' : deliveryNote ? 'deliveries differ' : 'identical'
  return { ...base, status, maxDelta, differingNodes: differing.size, first, deliveryNote }
}

const fmt = (q: readonly number[] | null) => (q ? `[${q.map((v) => +v.toFixed(3)).join(', ')}]` : 'none')

async function main() {
  const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: {
      tolerance: { type: 'string', default: '0.001' },
      scale: { type: 'string', default: '1' },
      filter: { type: 'string' },
      details: { type: 'boolean', default: false },
    },
  })
  const tolerance = Number(values.tolerance)
  const scales = values.scale!.split(',').map(Number)
  const args = positionals.length
    ? positionals
    : [`yoga=${resolve(HERE, 'build/libprovider-yoga.dylib')}`, `starlight=${resolve(HERE, 'build/libprovider-starlight.dylib')}`, `css=${resolve(HERE, 'build/libprovider-css.dylib')}`]
  const providers = args.map((arg) => {
    const eq = arg.indexOf('=')
    const path = resolve(eq > 0 ? arg.slice(eq + 1) : arg)
    const name = eq > 0 ? arg.slice(0, eq) : basename(path).replace(/^lib(provider-)?/, '').replace(/\.dylib$/, '')
    return { name, path }
  })

  const report: Record<string, unknown> = { tolerance, providers, scales: {} as Record<string, unknown> }
  for (const scale of scales) {
    const runs: ProviderRun[] = []
    for (const p of providers) {
      const out = resolve(HERE, `build/results/${p.name}@${scale}.json`)
      const cmd = ['bun', resolve(HERE, 'run.ts'), '--provider', p.path, '--name', p.name, '--scale', String(scale), '--out', out]
      if (values.filter) cmd.push('--filter', values.filter)
      const proc = Bun.spawnSync(cmd, { stdout: 'inherit', stderr: 'inherit' })
      if (proc.exitCode !== 0) throw new Error(`run.ts failed for ${p.name} (exit ${proc.exitCode})`)
      runs.push(await Bun.file(out).json())
    }

    const pairs: [number, number][] = []
    for (let i = 0; i < runs.length; i++) for (let j = i + 1; j < runs.length; j++) pairs.push([i, j])
    const results: PairResult[][] = runs[0].scenarios.map((s, k) =>
      pairs.map(([i, j]) => compareScenario(runs[i].scenarios[k], runs[j].scenarios[k], runs[i].provider, runs[j].provider, tolerance)),
    )

    console.log(`\n## Scale ${scale} (pixelsPerPoint), tolerance ${tolerance} pt, NitroUI ${runs[0].nitroCommit.slice(0, 12)}\n`)
    console.log(`| # | scenario | ${pairs.map(([i, j]) => `${runs[i].provider} vs ${runs[j].provider}`).join(' | ')} |`)
    console.log(`|---:|---|${pairs.map(() => '---').join('|')}|`)
    results.forEach((row, k) => {
      const cells = row.map((r) => {
        if (r.status === 'identical') return 'identical'
        if (r.status === 'error') return `ERROR`
        if (r.status === 'deliveries differ') return 'same frames; deliveries differ'
        const delta = Number.isFinite(r.maxDelta) ? r.maxDelta.toFixed(3) : 'missing frame'
        return `differs: max ${delta} pt, ${r.differingNodes} node-pass(es); first \`${r.first!.id}\` ${r.first!.field} ${fmt(r.first!.a)} vs ${fmt(r.first!.b)}`
      })
      console.log(`| ${k + 1} | ${runs[0].scenarios[k].name} | ${cells.join(' | ')} |`)
    })
    for (const [pi, [i, j]] of pairs.entries()) {
      const col = results.map((row) => row[pi])
      const count = (s: PairResult['status']) => col.filter((r) => r.status === s).length
      console.log(
        `\n${runs[i].provider} vs ${runs[j].provider}: ${count('identical')} identical, ${count('deliveries differ')} same frames with different deliveries, ${count('differs')} differ, ${count('error')} errors (of ${col.length})`,
      )
    }

    // Details: first difference with the pass label, delivery differences, errors.
    const notes = results.flat().filter((r) => r.status !== 'identical')
    if (notes.length && values.details) {
      console.log('\n### Details\n')
      for (const r of notes) {
        console.log(`- ${r.scenario} [${r.a} vs ${r.b}]`)
        if (r.first) console.log(`  first difference in pass "${r.first.pass}", node ${r.first.id} ${r.first.field}: ${fmt(r.first.a)} vs ${fmt(r.first.b)}`)
        if (r.deliveryNote) console.log(`  deliveries: ${r.deliveryNote}`)
        if (r.error) console.log(`  error: ${r.error}`)
      }
    }

    // Frame deliveries per pass for scenarios with mutation steps (the "only affected frames" check).
    console.log('\n### Frames delivered per pass (redundant = same frame and insets as before)\n')
    console.log(`| scenario | pass | ${runs.map((r) => r.provider).join(' | ')} |`)
    console.log(`|---|---|${runs.map(() => '---').join('|')}|`)
    runs[0].scenarios.forEach((s, k) => {
      if (s.passes.length < 2) return
      s.passes.forEach((pass, p) => {
        const cells = runs.map((r) => {
          const ps = r.scenarios[k].passes[p]
          if (!ps) return '-'
          return `${ps.deliveries.length} (${ps.redundantDeliveries} redundant, ${ps.measureCalls} measures): ${ps.deliveries.map((d) => d.id).join(' ') || '—'}`
        })
        console.log(`| ${p === 0 ? s.name : ''} | ${pass.label} | ${cells.join(' | ')} |`)
      })
    })

    // Probes: row pitch.
    const probeScenarios = allScenarios.filter((s) => s.probes?.length && runs[0].scenarios.some((r) => r.name === s.name))
    if (probeScenarios.length) {
      console.log('\n### Probes\n')
      for (const s of probeScenarios) {
        for (const probe of s.probes!) {
          for (const r of runs) {
            const res = r.scenarios.find((x) => x.name === s.name)!
            const last = res.passes.at(-1)!
            const ys = probe.ids.map((id) => last.nodes[id]?.visible)
            const pitch = ys.slice(1).map((f, i) => (f && ys[i] ? +(f[1] - ys[i]![1]).toFixed(3) : NaN))
            const heights = ys.map((f) => (f ? +f[3].toFixed(3) : NaN))
            console.log(`- ${s.name} — ${r.provider}: pitch ${pitch.join('/')}; heights ${[...new Set(heights)].join('/')}`)
          }
        }
      }
    }
    ;(report.scales as Record<string, unknown>)[String(scale)] = {
      nitroCommit: runs[0].nitroCommit,
      results: results.flat(),
    }
  }
  mkdirSync(resolve(HERE, 'build'), { recursive: true })
  await Bun.write(resolve(HERE, 'build/report.json'), JSON.stringify(report, (_, v) => (v === Infinity ? 'Infinity' : v), 1))
  console.log(`\nreport: ${resolve(HERE, 'build/report.json')}`)
}

await main()

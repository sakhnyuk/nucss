#!/usr/bin/env bun
// Runs M1 scenarios (and the cards with the `layout` prop) through one provider with run.ts's own runProvider,
// recording each scenario's calls (lib/record.ts), and prints `{ provider, results: { <name>: { recording, result } } }`.
// A child of export.ts: one provider per process, as compare.ts runs them (NitroUI's prop setters bind to the
// provider loaded first).
//
//   NUC_RECORD=1 bun conformance/bench/record-m1.ts <provider.dylib> [--cards 1000]
import { parseArgs } from 'node:util'
import { beginRecording, endRecording, RECORDING_ENABLED, type Recording } from '../lib/record'
import type { Scenario, ScenarioResult } from '../lib/types'
import { runProvider } from '../run'
import { allScenarios } from '../scenarios'
import { cardsProps } from './cards'

const { values, positionals } = parseArgs({ allowPositionals: true, options: { cards: { type: 'string', default: '1000' } } })
if (!RECORDING_ENABLED || positionals.length !== 1) {
  console.error('usage: NUC_RECORD=1 bun record-m1.ts <provider.dylib> [--cards 1000]')
  process.exit(2)
}
const dylib = positionals[0]
const scenarios: Scenario[] = [...allScenarios, ...values.cards!.split(',').filter(Boolean).map((n) => cardsProps(Number(n)))]
const results: Record<string, { recording: Recording; result: ScenarioResult }> = {}
for (const scenario of scenarios) {
  beginRecording()
  const run = await runProvider({ dylib, name: 'record', scale: 1, scenarios: [scenario] })
  results[scenario.name] = { recording: endRecording(), result: run.scenarios[0] }
}
process.stdout.write(JSON.stringify({ provider: dylib, results }))

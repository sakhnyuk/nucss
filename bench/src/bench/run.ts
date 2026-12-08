// nuc-bench's app run (docs/internals/BENCH.md, layer 2), shared by every flavor of the bench app: launched with `-NucBench 1`
// (an intent extra on Android) the app opens the bench, runs it by itself and writes its samples through the probe
// (@nucss/bench) to a file the host script pulls. `NucBenchOnly <variant>/<cards>` (e.g. `classes/1000`) runs
// that case only, for profiling it; `NucBenchDelay <ms>` waits that long after the app starts (a profiler attaches
// meanwhile). The bench's steps are trace sections (Perfetto, Instruments) through the probe.
import { CssProbe } from '@nucss/bench'
import type { BenchResults } from './BenchScreen'

// The Android builds of the yoga and starlight flavors have no probe (bench/flavors.json): there the bench runs by a tap
// and shows its table only.
function makeProbe(): CssProbe | undefined {
  try {
    return new CssProbe()
  } catch {
    return undefined
  }
}
const probe = makeProbe()

export const benchAuto = (probe?.argument('NucBench') ?? '') !== ''
export const benchOnly = probe?.argument('NucBenchOnly') ?? ''
export const benchDelay = Number(probe?.argument('NucBenchDelay')) || 0
export const benchFrames = probe?.argument('NucFrames') ?? ''

export function writeBench(label: string, results: BenchResults) {
  probe?.write('nuc-bench-app.json', JSON.stringify({ label, results }))
}

export function benchMark(name: string, begin: boolean) {
  probe?.section(name, begin)
}

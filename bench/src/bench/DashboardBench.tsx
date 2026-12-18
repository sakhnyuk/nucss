// The showcase's Dashboard block as nuc-bench's app layer measures it (docs/internals/BENCH.md "Layer 2"), in the bench app's
// flavor `kit` (src/dashboard.tsx): at every launch (scripts/showcase-bench.sh passes `-NucBench 1`) it mounts the
// Dashboard, switches it to the dark theme (every token restyled), and unmounts it, RUNS times; each step timed from
// the start of React's render to its layout effect, which runs after NitroUI's layout and frame delivery, as the cards
// bench screen times its steps. The samples go to `nuc-bench-app.json` through @nucss/bench's probe, in the cards
// bench's format, so `conformance/bench/app-run.ts` and `scripts/nuc-bench compare` read them. `NucBenchOnly dashboard`
// keeps the case (there is one), `NucBenchDelay <ms>` waits before the run (a profiler attaches meanwhile),
// `NucBenchRuns <n>` sets RUNS (default 7).
import { CssProbe } from '@nucss/bench'
import { ScrollView, Text, View } from '@nucss/nitro-ui'
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { Dashboard } from '../../../showcase/src/blocks/Dashboard'

const probe = new CssProbe()
const runs = Number(probe.argument('NucBenchRuns')) || 7
const delay = Number(probe.argument('NucBenchDelay')) || 0
const LABEL = 'showcase dashboard'

type State = { show: boolean; dark: boolean }
const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms))
const median = (xs: number[]) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)] ?? 0

export function DashboardBench() {
  const [state, setState] = useState<State>({ show: false, dark: false })
  const [line, setLine] = useState('Running…')
  const start = useRef(0)
  const done = useRef<((ms: number) => void) | null>(null)
  // The start of this render: a step's time is from here to the layout effect below.
  start.current = performance.now()
  useLayoutEffect(() => {
    const end = performance.now()
    if (done.current !== null) probe.section('', false)
    done.current?.(end - start.current)
    done.current = null
  })
  const step = (name: string, patch: Partial<State>) =>
    new Promise<number>((resolve) => {
      done.current = resolve
      probe.section(`nuc-bench ${name} dashboard/1`, true)
      setState((s) => ({ ...s, ...patch }))
    })
  useEffect(() => {
    void (async () => {
      await sleep(delay)
      const samples: Record<string, number[]> = { mount: [], 'theme dark': [], unmount: [] }
      for (let r = 0; r < runs; r++) {
        await sleep(50)
        samples.mount!.push(await step('mount', { show: true, dark: false }))
        await sleep(30)
        samples['theme dark']!.push(await step('theme dark', { dark: true }))
        await sleep(30)
        samples.unmount!.push(await step('unmount', { show: false, dark: false }))
      }
      setLine(`${LABEL}, ${runs} runs, median ms: ${Object.entries(samples).map(([k, xs]) => `${k} ${median(xs).toFixed(1)}`).join(' · ')}`)
      probe.write('nuc-bench-app.json', JSON.stringify({ label: LABEL, results: [{ cards: 1, variant: 'dashboard', samples }] }))
    })()
    // Once, on mount.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])
  return (
    <ScrollView className="min-h-0 flex-1">
      <View className="flex flex-col gap-4 px-4 pt-16 pb-24">
        <Text className="text-sm text-muted-foreground">{line}</Text>
        {state.show ? (
          <View className={state.dark ? 'dark bg-background' : 'bg-background'}>
            <Dashboard />
          </View>
        ) : null}
      </View>
    </ScrollView>
  )
}

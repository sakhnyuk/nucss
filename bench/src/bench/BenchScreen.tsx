// On-device layout speed: one list of cards (an avatar, a title, a subtitle, a badge on every third card) in each
// variant, mounted and changed by script, each change timed from the start of React's render to its layout effect,
// which runs after NitroUI's layout and frame delivery (the host config's resetAfterCommit). Medians of RUNS runs, ms.
//
// The `layout`/`style` prop variant uses NitroUI's own components only, so this screen builds with any layout provider
// (scripts/bench-device.sh builds one app per provider). Other variants (nucss's classes) come in as props.
import {
  GestureRecognizerState,
  LongPressGestureRecognizer,
  ScrollView,
  ScrollViewContent,
  Text,
  View,
} from 'nitro-ui-renderer'
import { useEffect, useLayoutEffect, useRef, useState, type ComponentType } from 'react'

/** What a variant's list shows: `n` cards; `wide` widens the list's padding (every card is laid out again); `bump`
 *  pads the first card only; `allPad` pads every card. */
export type ListProps = { n: number; wide: boolean; bump: boolean; allPad: boolean }
export type Variant = { name: string; List: ComponentType<ListProps> }

const RUNS = 7
const SIZES = [200, 1000]

function PropsList({ n, wide, bump, allPad }: ListProps) {
  return (
    <View layout={{ flexDirection: 'column', paddingHorizontal: wide ? 28 : 12, paddingVertical: 12, rowGap: 8 }}>
      {Array.from({ length: n }, (_, i) => (
        <View
          key={i}
          layout={{ flexDirection: 'row', alignItems: 'center', padding: (bump && i === 0) || allPad ? 20 : 12, columnGap: 10 }}
          style={{ background: '#f0f0f3', cornerRadius: 12 }}
        >
          <View layout={{ width: 40, height: 40, flexShrink: 0 }} style={{ background: '#5b8def', cornerRadius: 20 }} />
          <View layout={{ flexDirection: 'column', flexGrow: 1, flexShrink: 1, rowGap: 2 }}>
            <Text fontSize={16} fontWeight="semibold">{`Card title number ${i}`}</Text>
            <Text fontSize={13} color="#8b8d98">{`A subtitle with a few more words to wrap ${i}`}</Text>
          </View>
          {i % 3 === 0 ? (
            <View layout={{ width: 24, height: 24, flexShrink: 0 }} style={{ background: '#e5484d', cornerRadius: 12 }} />
          ) : null}
        </View>
      ))}
    </View>
  )
}

export const propsVariant: Variant = { name: 'layout/style props', List: PropsList }

type State = { variant: number; show: boolean } & ListProps
const initial: State = { variant: 0, show: false, n: 0, wide: false, bump: false, allPad: false }

const median = (xs: number[]) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)] ?? 0
const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms))

/** Every step's samples, ms, by list size and variant: what `onDone` gets (nuc-bench's app run, docs/internals/BENCH.md). */
export type BenchResults = { cards: number; variant: string; samples: Record<string, number[]> }[]

export function BenchScreen({
  variants = [propsVariant],
  label,
  autoRun = false,
  only = '',
  delay = 0,
  mark,
  onDone,
}: {
  variants?: Variant[]
  label?: string
  /** Runs once on mount, without a tap (a launch argument asked for it). */
  autoRun?: boolean
  /** Only the cases whose `<variant name>/<cards>` contains this text (`classes/1000`); empty: every case. */
  only?: string
  /** With `autoRun`: ms to wait before the run (a profiler attaches to the app meanwhile). */
  delay?: number
  /** Begins / ends a trace section around each step (`nuc-bench mount classes/1000`), for a profile of the app. */
  mark?: (name: string, begin: boolean) => void
  onDone?: (results: BenchResults) => void
}) {
  const [state, setState] = useState<State>(initial)
  const [lines, setLines] = useState<string[]>([])
  const [running, setRunning] = useState(false)
  const start = useRef(0)
  const done = useRef<((ms: number) => void) | null>(null)
  // The start of this render: the time of a step is from here to the layout effect below.
  start.current = performance.now()
  useLayoutEffect(() => {
    const end = performance.now()
    if (done.current !== null) mark?.('', false)
    done.current?.(end - start.current)
    done.current = null
  })
  const step = (name: string, patch: Partial<State>) =>
    new Promise<number>((resolve) => {
      done.current = resolve
      mark?.(`nuc-bench ${name}`, true)
      setState((s) => ({ ...s, ...patch }))
    })

  const run = async () => {
    setRunning(true)
    const results: BenchResults = []
    const out: string[] = [`${label ?? 'this build'}, ${RUNS} runs, median ms`]
    setLines(out)
    for (const n of SIZES) {
      for (let v = 0; v < variants.length; v++) {
        if (only !== '' && !`${variants[v]!.name}/${n}`.includes(only)) continue
        const t: Record<string, number[]> = { mount: [], 'relayout all': [], 'one card': [], 'all cards padding': [], unmount: [] }
        const c = `${variants[v]!.name}/${n}`
        for (let r = 0; r < RUNS; r++) {
          await sleep(50)
          t.mount!.push(await step(`mount ${c}`, { variant: v, show: true, n, wide: false, bump: false, allPad: false }))
          await sleep(30)
          t['relayout all']!.push(await step(`relayout all ${c}`, { wide: true }))
          await sleep(30)
          t['one card']!.push(await step(`one card ${c}`, { bump: true }))
          await sleep(30)
          t['all cards padding']!.push(await step(`all cards padding ${c}`, { allPad: true }))
          await sleep(30)
          t.unmount!.push(await step(`unmount ${c}`, { show: false, wide: false, bump: false, allPad: false }))
        }
        const row = Object.entries(t)
          .map(([k, xs]) => `${k} ${median(xs).toFixed(1)}`)
          .join(' · ')
        out.push(`${n} cards, ${variants[v]!.name}: ${row}`)
        setLines([...out])
        results.push({ cards: n, variant: variants[v]!.name, samples: t })
      }
    }
    setRunning(false)
    onDone?.(results)
  }
  useEffect(() => {
    if (autoRun) void sleep(delay).then(run)
    // Once, on mount.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  const Variant = variants[state.variant]!
  return (
    <ScrollView layout={{ flex: 1 }}>
      <ScrollViewContent>
        <View layout={{ padding: 16, rowGap: 8 }}>
          <View
            layout={{ padding: 12, alignSelf: 'flex-start' }}
            style={{ background: running ? '#8b8d98' : '#5b8def', cornerRadius: 10 }}
            gestureRecognizers={running ? undefined : [tap(run)]}
          >
            <Text color="white" fontSize={16}>
              {running ? 'Running…' : 'Run'}
            </Text>
          </View>
          {lines.map((l, i) => (
            <Text key={String(i)} fontSize={13}>
              {l}
            </Text>
          ))}
        </View>
        {state.show ? <Variant.List n={state.n} wide={state.wide} bump={state.bump} allPad={state.allPad} /> : null}
      </ScrollViewContent>
    </ScrollView>
  )
}

/** A tap: NitroUI's long press with no delay, ended inside the view. */
function tap(onTap: () => void) {
  const g = new LongPressGestureRecognizer()
  g.minimumPressDuration = 0
  g.onLongPress = ({ state }) => {
    if (state === GestureRecognizerState.Ended) onTap()
  }
  return g
}

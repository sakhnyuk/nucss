// `@keyframes` animations on views inside the cells of NitroUI's `List`, and on the screens of a stack
// (docs/internals/MOTION.md, "Animations taken off the layers"). A list reuses its cells and keeps a row's views in
// them: on iOS UIKit removes every animation of a reused cell's views. The animation must run all the same, at the
// time the engine's clock says, as it does outside a list.
//
// What is read is the value on screen at a moment, not pixels: iOS the presentation layer's opacity, Android the
// view's alpha (the UI thread sets it each frame).
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { View } from '@nucss/core'
import { CssProbe } from '@nucss/bench'
import { Platform } from 'nitro-ui-core'
import { createStackNavigator, NavigationContainer } from 'nitro-ui-navigation'
import { createListDataSource, List, type ListRenderers } from 'nitro-ui-renderer'
import type { NativeView } from '../../conformance/css/values'
import './list-motion-probe.css'

const probe = new CssProbe()
const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))

/** The opacity the platform shows for the view at this moment. */
function shown(view: unknown): number {
  const v = JSON.parse(probe.read(view as never)) as NativeView
  return Math.round((v.layer?.shown?.opacity ?? v.alpha) * 1000) / 1000
}

/** The view's opacity at `count` moments `gap` ms apart. */
async function samples(view: () => unknown, count = 8, gap = 70): Promise<number[]> {
  const out: number[] = []
  for (let i = 0; i < count; i++) {
    out.push(shown(view()))
    await sleep(gap)
  }
  return out
}

/** A value that moves: several different readings, all inside the key frames' range. */
function expectRunning(values: number[], low: number, high: number): void {
  expect({ distinct: new Set(values).size >= 4, values }).toEqual({ distinct: true, values })
  for (const v of values) {
    expect(v).toBeGreaterThanOrEqual(low - 0.01)
    expect(v).toBeLessThanOrEqual(high + 0.01)
  }
}

type Rows = { dot: { motion: string }; late: { motion: string } }
const dots: Record<string, unknown> = {}
const row = ({ item }: { item: { key: string; data: { motion: string } } }) => (
  <View className="lm-row">
    <View className={`lm-dot ${item.data.motion}`} ref={(r: unknown) => { dots[item.key] = r }} />
  </View>
)
// Two types: a row of a type the list has no cell of yet gets a cell made for it.
const renderers: ListRenderers<Rows> = { dot: row, late: row }
/** 40 rows. With `late` the last four are of a type of their own: the list makes their cells when it first comes to them. */
const rows = (motion: string, prefix = 'r', late = false) =>
  Array.from({ length: 40 }, (_, i) => ({ key: `${prefix}${i}`, type: late && i >= 36 ? ('late' as const) : ('dot' as const), data: { motion } }))

async function mount(motion: string, count = 40, late = false) {
  for (const k of Object.keys(dots)) delete dots[k]
  const source = createListDataSource<Rows>()
  source.replaceData(rows(motion, 'r', late).slice(0, count))
  let wrap: unknown
  await render(
    <View className="lm-wrap" ref={(r: unknown) => { wrap = r }}>
      <List dataSource={source} renderers={renderers} estimatedItemSize={40} layout={{ flex: 0, height: 160 }} />
    </View>,
  )
  await waitFor(() => expect(dots['r0'] != null && dots['r1'] != null).toBe(true), { timeout: 5000 })
  // The cells are on screen: the list has a range to scroll.
  if (count > 4) await waitFor(() => expect(probe.scrollState(wrap as never)[3]).toBeGreaterThan(0), { timeout: 5000 })
  return { wrap, source }
}

it('outside a list a keyframe animation runs (what the list cases are compared with)', async () => {
  let dot: unknown
  await render(
    <View className="lm-wrap">
      <View className="lm-dot lm-pulse" ref={(r: unknown) => { dot = r }} />
    </View>,
  )
  await waitFor(() => expect(dot !== undefined).toBe(true))
  await sleep(100)
  expectRunning(await samples(() => dot), 0.2, 1)
})

it("a keyframe animation on a view in a list's first cells runs", async () => {
  await mount('lm-pulse')
  await sleep(100)
  expectRunning(await samples(() => dots['r0']), 0.2, 1)
  expectRunning(await samples(() => dots['r2']), 0.2, 1)
})

it('it runs in a row added to a list on screen, in a cell the list makes for it', async () => {
  const { source } = await mount('', 2)
  await sleep(300)
  // As a chat's "typing" row: a new row of its own type, so the list makes a cell for it.
  source.replaceData([...rows('').slice(0, 2), { key: 'late', type: 'late' as const, data: { motion: 'lm-pulse' } }])
  await waitFor(() => expect(dots['late'] != null).toBe(true), { timeout: 5000 })
  await sleep(300)
  expectRunning(await samples(() => dots['late']), 0.2, 1)
})

it('it runs in a cell the list makes when it scrolls to a row', async () => {
  const { wrap } = await mount('lm-pulse', 40, true)
  const range = probe.scrollState(wrap as never)[3]!
  expect(probe.scrollTo(wrap as never, 0, range, false)).toBe(true)
  await waitFor(() => expect(dots['r39'] != null).toBe(true), { timeout: 5000 })
  await sleep(150)
  // Rows of a type the list had no cell of: no cell is reused for them.
  expectRunning(await samples(() => dots['r39']), 0.2, 1)
  expectRunning(await samples(() => dots['r37']), 0.2, 1)
})

const Stack = createStackNavigator()
let plain: unknown
function First() {
  return <View className="lm-wrap" />
}
const pushedSource = createListDataSource<Rows>()
function Pushed() {
  return (
    <View className="lm-wrap">
      <View className="lm-dot lm-pulse" ref={(r: unknown) => { plain = r }} />
      <List dataSource={pushedSource} renderers={renderers} estimatedItemSize={40} layout={{ flex: 0, height: 160 }} />
    </View>
  )
}

it('it runs on a screen a stack pushes: in a view of the screen and in the cells of its list', async () => {
  for (const k of Object.keys(dots)) delete dots[k]
  pushedSource.replaceData(rows('lm-pulse'))
  const navigation: { current: { navigate(name: string): void } | null } = { current: null }
  await render(
    <View className="lm-screen">
      <NavigationContainer ref={navigation as never}>
        <Stack.Navigator>
          <Stack.Screen name="First" component={First} />
          <Stack.Screen name="Pushed" component={Pushed} />
        </Stack.Navigator>
      </NavigationContainer>
    </View>,
  )
  await waitFor(() => expect(navigation.current).not.toBeNull())
  await sleep(300)
  navigation.current!.navigate('Pushed')
  await waitFor(() => expect(plain != null).toBe(true), { timeout: 4000 })
  await waitFor(() => expect(Object.keys(dots)).toContain('r0'), { timeout: 4000 })
  // The push itself is an animation of the platform's.
  await sleep(900)
  expectRunning(await samples(() => plain), 0.2, 1)
  expectRunning(await samples(() => dots['r0']), 0.2, 1)
  expectRunning(await samples(() => dots['r2']), 0.2, 1)
}, 15000)

let under: unknown
function Under() {
  return (
    <View className="lm-wrap" ref={(r: unknown) => { under = r }}>
      <List dataSource={pushedSource} renderers={renderers} estimatedItemSize={40} layout={{ flex: 0, height: 160 }} />
    </View>
  )
}
function Over() {
  return <View className="lm-wrap" />
}

it('it runs in reused cells of a screen that was under another one: its views left the window and came back', async () => {
  for (const k of Object.keys(dots)) delete dots[k]
  pushedSource.replaceData(rows('lm-pulse'))
  const navigation: { current: { navigate(name: string): void; goBack(): void } | null } = { current: null }
  await render(
    <View className="lm-screen">
      <NavigationContainer ref={navigation as never}>
        <Stack.Navigator>
          <Stack.Screen name="Under" component={Under} />
          <Stack.Screen name="Over" component={Over} />
        </Stack.Navigator>
      </NavigationContainer>
    </View>,
  )
  await waitFor(() => expect(navigation.current !== null && dots['r0'] != null).toBe(true), { timeout: 5000 })
  await sleep(300)
  navigation.current!.navigate('Over')
  await sleep(1200)
  navigation.current!.goBack()
  await sleep(1200)
  expectRunning(await samples(() => dots['r0']), 0.2, 1)
  // Then the list reuses its cells.
  const range = probe.scrollState(under as never)[3]!
  expect(probe.scrollTo(under as never, 0, range / 2, false)).toBe(true)
  await waitFor(() => expect(dots['r20'] != null).toBe(true), { timeout: 5000 })
  await sleep(150)
  expectRunning(await samples(() => dots['r20']), 0.2, 1)
  expect(probe.scrollTo(under as never, 0, 0, false)).toBe(true)
  await waitFor(() => expect(dots['r0'] != null).toBe(true), { timeout: 5000 })
  await sleep(300)
  expectRunning(await samples(() => dots['r0']), 0.2, 1)
}, 15000)

it('it runs in a reused cell: after the list scrolled away and back, and when a row gets a new key', async () => {
  const { wrap, source } = await mount('lm-pulse')
  const range = probe.scrollState(wrap as never)[3]!
  expect(probe.scrollTo(wrap as never, 0, range / 2, false)).toBe(true)
  await waitFor(() => expect(dots['r20'] != null).toBe(true), { timeout: 5000 })
  await sleep(150)
  // A row in the middle, of the first rows' type: its cell is one of theirs.
  expectRunning(await samples(() => dots['r20']), 0.2, 1)
  expect(probe.scrollTo(wrap as never, 0, 0, false)).toBe(true)
  await sleep(300)
  expectRunning(await samples(() => dots['r0']), 0.2, 1)
  // New keys for the same rows, as a chat's "typing" row gets one with every message: the list reuses the cells.
  for (const k of Object.keys(dots)) delete dots[k]
  source.replaceData(rows('lm-pulse', 'n'))
  await waitFor(() => expect(dots['n0'] != null).toBe(true), { timeout: 5000 })
  await sleep(300)
  expectRunning(await samples(() => dots['n0']), 0.2, 1)
})

it('an animation in a cell is where its own clock says, not started again when the cell comes on screen', async () => {
  const started = Date.now()
  const { wrap } = await mount('lm-run')
  const range = probe.scrollState(wrap as never)[3]!
  // 20 s from 0 to 1: after t seconds the opacity is t / 20. The first row is read after the list went away from it
  // and came back, about 3 s into its run.
  await sleep(1200)
  expect(probe.scrollTo(wrap as never, 0, range, false)).toBe(true)
  await sleep(1200)
  expect(probe.scrollTo(wrap as never, 0, 0, false)).toBe(true)
  await waitFor(() => expect(dots['r0'] != null).toBe(true), { timeout: 5000 })
  await sleep(600)
  const value = shown(dots['r0'])
  const elapsed = (Date.now() - started) / 1000
  // Started when the row was first styled (a little after `started`), and never again.
  expect(value).toBeGreaterThan((elapsed - 1.5) / 20)
  expect(value).toBeLessThan((elapsed + 0.2) / 20)
}, 15000)

// A transition is taken off the same way on iOS, and is not put back there (docs/internals/MOTION.md, "Animations
// taken off the layers"): the view shows the transition's end value. Android plays every frame itself, from
// the time, so there it goes on.
it('a transition in flight in a reused cell: on iOS at its end value, on Android where its clock says', async () => {
  const { wrap, source } = await mount('lm-fade')
  const range = probe.scrollState(wrap as never)[3]!
  await sleep(300)
  const started = Date.now()
  // The same rows with another class: 20 s from 1 to 0.
  source.replaceData(rows('lm-fade lm-faded'))
  await sleep(1200)
  const before = shown(dots['r0'])
  expect(before).toBeGreaterThan(0.8)
  expect(before).toBeLessThan(1)
  expect(probe.scrollTo(wrap as never, 0, range, false)).toBe(true)
  await sleep(1200)
  expect(probe.scrollTo(wrap as never, 0, 0, false)).toBe(true)
  await waitFor(() => expect(dots['r0'] != null).toBe(true), { timeout: 5000 })
  await sleep(600)
  const value = shown(dots['r0'])
  const elapsed = (Date.now() - started) / 1000
  if (Platform.OS === 'ios') {
    expect(value).toBe(0)
  } else {
    expect(value).toBeGreaterThan(1 - (elapsed + 0.2) / 20)
    expect(value).toBeLessThan(1 - (elapsed - 1.5) / 20)
  }
}, 15000)

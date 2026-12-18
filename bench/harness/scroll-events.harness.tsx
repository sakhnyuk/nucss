// `onScroll` and the `ref` of nucss's `ScrollView` (docs/SCROLL.md): NitroUI's own props of its scroll view, on a
// scroll view that CSS sizes, pads and paints. The probe sets the platform scroll view's offset (`scrollTo`); the
// event is NitroUI's, read as it comes.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { ScrollView, View, type ScrollEvent } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import type { ScrollView as NativeScrollView } from 'nitro-ui-renderer/hybrids'
import type { ReactNode } from 'react'
import type { NativeView } from '../../conformance/css/values'
import './scroll-events-probe.css'

const probe = new CssProbe()
const NO_BARS = { showsVerticalScrollIndicator: false, showsHorizontalScrollIndicator: false }
const RED = '#ff0000'
const hex = (argb: number) => {
  if (argb < 0) return 'outside'
  const [r, g, b] = [(argb >>> 16) & 255, (argb >>> 8) & 255, argb & 255]
  return 255 - r + g + b <= 12 ? RED : '#' + (argb >>> 0).toString(16).padStart(8, '0').slice(2)
}

const column = (
  <>
    <View className="se-c" /><View className="se-c" /><View className="se-c" /><View className="se-c" />
  </>
)

/** A scroll view with the handler (or none), and what the test reads of it. */
async function mount(className: string, onScroll: ((event: ScrollEvent) => void) | undefined, children: ReactNode = column) {
  const refs: { wrap?: unknown; scroll: NativeScrollView | null } = { scroll: null }
  const tree = (handler: ((event: ScrollEvent) => void) | undefined) => (
    <View className="se-wrap" ref={(r: unknown) => { refs.wrap = r }}>
      <ScrollView className={`se-s ${className}`} {...NO_BARS} onScroll={handler} ref={(r) => { refs.scroll = r }}>
        {children}
      </ScrollView>
    </View>
  )
  const result = await render(tree(onScroll))
  await waitFor(() => expect(probe.scrollState(refs.scroll as never).length).toBe(6))
  const scale = (JSON.parse(probe.read(refs.wrap as never)) as NativeView).pixelScale ?? 1
  const range = () => {
    const [, , x, y] = probe.scrollState(refs.scroll as never) as number[]
    return { x: x!, y: y! }
  }
  return {
    refs,
    scale,
    range,
    scrollTo: (x: number, y: number) => probe.scrollTo(refs.scroll as never, x, y, false),
    with: (handler: ((event: ScrollEvent) => void) | undefined) => result.rerender(tree(handler)),
    at: (x: number, y: number) => hex(probe.sample(refs.wrap as never, x, y)),
  }
}

/** Asserts a scroll range sits on the device pixel grid within 1 device pixel of `expected` (exact at integer scale). */
function expectRange(actual: number, expected: number, scale: number) {
  expect(Math.abs(actual * scale - Math.round(actual * scale))).toBeLessThan(1e-3)
  expect(Math.abs(actual - expected)).toBeLessThanOrEqual(Number.isInteger(scale) ? 1e-4 : 1 / scale)
}

const offsets = (events: ScrollEvent[]) => events.map((e) => [Math.round(e.contentOffset.x), Math.round(e.contentOffset.y)])

it('onScroll gives the content offset when the scroll view scrolls', async () => {
  const events: ScrollEvent[] = []
  const s = await mount('', (e) => events.push(e))
  await waitFor(() => expectRange(s.range().y, 300, s.scale))
  s.scrollTo(0, 150)
  await waitFor(() => expect(offsets(events).at(-1)).toEqual([0, 150]))
  s.scrollTo(0, 40)
  await waitFor(() => expect(offsets(events).at(-1)).toEqual([0, 40]))
})

it('onScroll gives the horizontal offset of content wider than the scroll view', async () => {
  const events: ScrollEvent[] = []
  const s = await mount('', (e) => events.push(e), <View className="se-wide" />)
  await waitFor(() => expectRange(s.range().x, 300, s.scale))
  s.scrollTo(120, 0)
  await waitFor(() => expect(offsets(events).at(-1)).toEqual([120, 0]))
})

it('under a CSS border and padding the offset counts from where the content rests', async () => {
  const events: ScrollEvent[] = []
  const s = await mount('se-pad', (e) => events.push(e))
  // Border 10, padding 7: a padding box of 80; four children of 100 and the padding, 414.
  await waitFor(() => expectRange(s.range().y, 334, s.scale))
  s.scrollTo(0, 100)
  await waitFor(() => expect(offsets(events).at(-1)).toEqual([0, 100]))
})

it('a new handler replaces the old one, and a removed handler is not called', async () => {
  const first: ScrollEvent[] = []
  const second: ScrollEvent[] = []
  const s = await mount('', (e) => first.push(e))
  await waitFor(() => expectRange(s.range().y, 300, s.scale))
  s.scrollTo(0, 50)
  await waitFor(() => expect(first.length).toBeGreaterThan(0))
  await s.with((e) => second.push(e))
  const before = first.length
  s.scrollTo(0, 100)
  await waitFor(() => expect(offsets(second).at(-1)).toEqual([0, 100]))
  expect(first.length).toBe(before)
  await s.with(undefined)
  const [a, b] = [first.length, second.length]
  s.scrollTo(0, 150)
  await waitFor(() => expect(Math.round((probe.scrollState(s.refs.scroll as never) as number[])[1]!)).toBe(150))
  await new Promise<void>((resolve) => setTimeout(resolve, 100))
  expect([first.length, second.length]).toEqual([a, b])
})

it("the ref is NitroUI's native scroll view", async () => {
  const s = await mount('', undefined)
  const view = s.refs.scroll!
  expect(typeof view.setOnScroll).toBe('function')
  expect(view.showsVerticalScrollIndicator).toBe(false)
  // Set through the ref, as on NitroUI's own component.
  const events: ScrollEvent[] = []
  view.setOnScroll((e) => events.push(e))
  await waitFor(() => expectRange(s.range().y, 300, s.scale))
  s.scrollTo(0, 60)
  await waitFor(() => expect(offsets(events).at(-1)).toEqual([0, 60]))
  view.setOnScroll(undefined)
})

it("what nucss paints on the scroll view stays in place while a handler listens", async () => {
  // iOS: NitroUI takes the scroll view's delegate for the events; nucss follows the offset by observing it.
  let count = 0
  const s = await mount('se-painted', () => { count++ })
  await waitFor(() => expect(s.range().y).toBeGreaterThan(150))
  const read = () => [s.at(150, 50), s.at(150, 95)]
  expect(read()).toEqual([RED, RED])
  for (const y of [1, 33, 150, 310]) {
    s.scrollTo(0, y)
    expect(read()).toEqual([RED, RED])
  }
  await waitFor(() => expect(count).toBeGreaterThan(0))
})

// nucss's styling on NitroUI's scroll view, in the real app (docs/SCROLL.md): does the scroll view's own box
// stay in place while its content scrolls, is the scroll range right under a border and padding, where does the
// content start, does an axis `overflow` closes pan. Scrolling itself is NitroUI's: the probe only reads the
// platform's scroll view and sets its offset (`scrollState`, `scrollTo`), and reads pixels of a wrapper the size of
// the scroll view (`sample`). Expectations are CSS's; where a platform departs, the test states the fact and names
// the limit, so it fails the day the limit goes.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { ScrollView, View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import { Platform } from 'nitro-ui-core'
import { ScrollView as NitroScrollView, ScrollViewContent as NitroScrollViewContent, View as NitroView } from 'nitro-ui-renderer'
import './scroll-style-probe.css'

const probe = new CssProbe()
const ios = Platform.OS === 'ios'
const RED = '#ff0000'
const WHITE = '#ffffff'
const BLUE = '#0000ff'
/** The color read, as the nearest of the three the test draws (a screen's color management moves a channel by a step). */
const hex = (argb: number) => {
  if (argb < 0) return 'outside'
  const [r, g, b] = [(argb >>> 16) & 255, (argb >>> 8) & 255, argb & 255]
  for (const name of [RED, WHITE, BLUE]) {
    const [nr, ng, nb] = [1, 3, 5].map((i) => parseInt(name.slice(i, i + 2), 16))
    if (Math.abs(r - nr!) + Math.abs(g - ng!) + Math.abs(b - nb!) <= 12) return name
  }
  return '#' + (argb >>> 0).toString(16).padStart(8, '0').slice(2)
}

/** The scroll indicators are the platform's and are drawn over the box while it scrolls: off, for the pixels. */
const NO_BARS = { showsVerticalScrollIndicator: false, showsHorizontalScrollIndicator: false }
/** After the platform's own layout pass (Android lays a scroll view's content out again in it). */
const settled = () => new Promise<void>((resolve) => setTimeout(resolve, 120))

type Frame = { x: number; y: number; width: number; height: number }
type Ref = { getFrameInWindow(): Frame } | undefined

/** A scroll view of 200 x 100 in a white wrapper of its size, four 100 x 100 blue children in its left half. */
async function mount(className: string, children?: React.ReactNode, wrap = 'ss-wrap ss-below') {
  const refs: { wrap?: unknown; scroll?: unknown; first?: Ref; last?: Ref } = {}
  const result = await render(
    <View className={wrap} ref={(r: unknown) => { refs.wrap = r }}>
      <ScrollView className={`ss-s ${className}`} {...NO_BARS} ref={(r: unknown) => { refs.scroll = r }}>
        {children ?? (
          <>
            <View className="ss-c" ref={(r: unknown) => { refs.first = r as Ref }} />
            <View className="ss-c" />
            <View className="ss-c" />
            <View className="ss-c" ref={(r: unknown) => { refs.last = r as Ref }} />
          </>
        )}
      </ScrollView>
    </View>,
  )
  await waitFor(() => expect(probe.scrollState(refs.scroll as never).length).toBe(6))
  const scale = (JSON.parse(probe.read(refs.wrap as never)) as { pixelScale?: number }).pixelScale ?? 1
  const state = () => {
    const [x, y, rangeX, rangeY, canX, canY] = probe.scrollState(refs.scroll as never) as number[]
    return { x: x!, y: y!, rangeX: rangeX!, rangeY: rangeY!, canX: canX === 1, canY: canY === 1 }
  }
  return {
    refs,
    result,
    scale,
    state,
    scrollTo: (x: number, y: number, beyond = false) => probe.scrollTo(refs.scroll as never, x, y, beyond),
    /** The color the screen shows at a point of the wrapper (the scroll view's box, not scrolled). */
    at: (x: number, y: number) => hex(probe.sample(refs.wrap as never, x, y)),
  }
}

/** An integer scroll offset snapped to the platform's pixel grid (`round(v * scale) / scale` on Android, exact on iOS). */
const snapOffset = (v: number, scale: number) => (ios ? v : Math.round(v * scale) / scale)

/** Asserts a scroll range sits on the device pixel grid within 1 device pixel of `expected` (exact at integer scale). */
function expectRange(actual: number, expected: number, scale: number) {
  expect(Math.abs(actual * scale - Math.round(actual * scale))).toBeLessThan(1e-3)
  expect(Math.abs(actual - expected)).toBeLessThanOrEqual(Number.isInteger(scale) ? 1e-4 : 1 / scale)
}

/** The colors at the points, at rest and with the content scrolled by 150. */
async function atRestAndScrolled(className: string, points: [number, number][]) {
  const s = await mount(className)
  await waitFor(() => expect(s.state().rangeY).toBeGreaterThan(150))
  const read = () => points.map(([x, y]) => s.at(x, y))
  const rest = read()
  s.scrollTo(0, 150)
  expect(s.state().y).toBe(snapOffset(150, s.scale))
  return { rest, scrolled: read() }
}

it('a background color and a uniform border stay in place while the content scrolls', async () => {
  expect(await atRestAndScrolled('ss-bg', [[150, 50]])).toEqual({ rest: [RED], scrolled: [RED] })
  // The bottom border and the right one.
  expect(await atRestAndScrolled('ss-border', [[150, 95], [195, 50]])).toEqual({ rest: [RED, RED], scrolled: [RED, RED] })
  // One rounded corner (one radius: the layer's own corner): inside the box, and outside the corner.
  expect(await atRestAndScrolled('ss-corner', [[150, 50], [198, 98]])).toEqual({ rest: [RED, WHITE], scrolled: [RED, WHITE] })
})

// What nucss's painter draws with layers or drawables of its own. On iOS they are sublayers (or the mask) of the
// scroll view's layer, which a `UIScrollView` moves with its content: the painter keeps them at the visible box
// (`ios/Paint/ScrollBox.swift`).
const PAINTED: { name: string; className: string; points: [number, number][]; want: string[]; iosOnly?: string }[] = [
  { name: 'a gradient background', className: 'ss-gradient', points: [[150, 50]], want: [RED] },
  { name: 'a border on one side', className: 'ss-side', points: [[150, 95]], want: [RED] },
  { name: 'an inset shadow', className: 'ss-inset', points: [[150, 95]], want: [RED] },
  // Inside the box, and outside its larger rounded corner.
  { name: 'corners with different radii', className: 'ss-radii', points: [[150, 50], [198, 98]], want: [RED, WHITE] },
  // Inside the clipped box, and in the 20 px the clip path cuts off its bottom.
  { name: 'a clip path', className: 'ss-clip', points: [[150, 50], [150, 90]], want: [RED, WHITE], iosOnly: "clip-path isn't drawn on Android yet" },
  // Inside the mask, and in the 20 px under it.
  { name: 'a mask', className: 'ss-mask', points: [[150, 50], [150, 90]], want: [RED, WHITE] },
  { name: 'an outline', className: 'ss-outline', points: [[150, 97]], want: [RED] },
]

for (const p of PAINTED) {
  if (p.iosOnly !== undefined && !ios) continue
  it(`${p.name} stays in place while the content scrolls`, async () => {
    const got = await atRestAndScrolled(p.className, p.points)
    expect(got).toEqual({ rest: p.want, scrolled: p.want })
  })

  it(`${p.name} stays in place at every offset of a scroll, past its ends too`, async () => {
    // Read right after each offset is set, in the same turn: where the layers are when the frame is drawn. The
    // offsets a drag, a deceleration and a bounce pass through (Android's scrollers stop at their ends).
    const s = await mount(p.className)
    await waitFor(() => expect(s.state().rangeY).toBeGreaterThan(150))
    const seen = new Set<string>()
    for (const y of [-60, -20, 0, 0.5, 33, 150, 299.5, 300, 320, 360, 300, 10, 0]) {
      s.scrollTo(0, y, true)
      seen.add(p.points.map(([px, py]) => s.at(px, py)).join(' '))
    }
    expect([...seen]).toEqual([p.want.join(' ')])
  })
}

it("the painted layers stay in place during the platform's own animated scroll", async () => {
  // The platform moves the offset frame by frame (what a deceleration does); the box is read between its frames.
  const s = await mount('ss-gradient ss-side')
  await waitFor(() => expect(s.state().rangeY).toBeGreaterThan(250))
  probe.scrollAnimated(s.refs.scroll as never, 0, 250)
  const target = snapOffset(250, s.scale)
  const offsets = new Set<number>()
  const seen = new Set<string>()
  for (let i = 0; i < 40 && s.state().y < target; i++) {
    offsets.add(Math.round(s.state().y))
    // The gradient in the right half, and the bottom border.
    seen.add(`${s.at(150, 50)} ${s.at(150, 95)}`)
    await new Promise((resolve) => setTimeout(resolve, 8))
  }
  await waitFor(() => expect(s.state().y).toBe(target), { timeout: 3000 })
  seen.add(`${s.at(150, 50)} ${s.at(150, 95)}`)
  // Never anywhere else than at its place — and on iOS, where the painter moves its layers with the offset, read at
  // several offsets on the way (Android's animated scroll advances with the screen's frames, which a test in the
  // same thread doesn't always see; there the box is the view's background and nothing follows the offset).
  if (ios) expect(offsets.size).toBeGreaterThan(2)
  expect([...seen]).toEqual([`${RED} ${RED}`])
})

for (const p of PAINTED) {
  if (p.iosOnly !== undefined && !ios) continue
  it(`a scroll view under the status bar: ${p.name} is where its box is, at rest and scrolled`, async () => {
    // At the top of the screen iOS adds the safe area to the scroll view (`contentInsetAdjustmentBehavior`): its
    // content rests lower and its bounds start above zero, without a finger.
    const s = await mount(p.className, undefined, 'ss-wrap')
    await waitFor(() => expect(s.state().rangeY).toBeGreaterThan(150))
    expect(s.state().y).toBe(0)
    let points = p.points
    if (ios) {
      const box = (s.refs.scroll as Ref)!.getFrameInWindow()
      const inset = s.refs.first!.getFrameInWindow().y - box.y
      expect(inset).toBeGreaterThan(20)
      expect(inset).toBeLessThan(box.height)
      // UIKit tints the scrolled gradient under the bar. Sample halfway down the exposed part of the box.
      if (p.className === 'ss-gradient') points = p.points.map(([x]) => [x, (inset + box.height) / 2])
    }
    const read = () => points.map(([x, y]) => s.at(x, y))
    expect(read()).toEqual(p.want)
    s.scrollTo(0, 150)
    expect(s.state().y).toBe(snapOffset(150, s.scale))
    expect(read()).toEqual(p.want)
  })
}

it('the scroll range is the content less the padding box, under a border and padding', async () => {
  // Border 10, padding 7: a padding box of 180 x 80; four children of 100 and the padding, 414.
  const s = await mount('ss-pad')
  await waitFor(() => expect(s.state().rangeY).toBeGreaterThan(0))
  expectRange(s.state().rangeY, 414 - 80, s.scale)
  s.scrollTo(0, 10_000)
  expect(s.state().y).toBe(s.state().rangeY)
  const scroll = (s.refs.scroll as Ref)!.getFrameInWindow()
  const last = s.refs.last!.getFrameInWindow()
  // The last child's end and the padding after it reach the padding box's end (border + padding each snap up to 1 px).
  expect(Math.abs((last.y + last.height + 7) - (scroll.y + scroll.height - 10))).toBeLessThanOrEqual(
    Number.isInteger(s.scale) ? 0.5 : 2 / s.scale,
  )
})

it('the content starts at the padding box, after the border and the padding', async () => {
  const s = await mount('ss-pad')
  await waitFor(() => expect(s.refs.first).toBeDefined())
  await settled()
  const scroll = (s.refs.scroll as Ref)!.getFrameInWindow()
  const first = s.refs.first!.getFrameInWindow()
  expect([Math.round(first.x - scroll.x), Math.round(first.y - scroll.y)]).toEqual([17, 17])
})

it('the content does not cover the border while it scrolls', async () => {
  const s = await mount('ss-border')
  await waitFor(() => expect(s.state().rangeY).toBeGreaterThan(150))
  await settled()
  // The top border over the children's column, and the first child under it.
  expect([s.at(50, 5), s.at(50, 15)]).toEqual([RED, BLUE])
  s.scrollTo(0, 150)
  expect([s.at(50, 5), s.at(50, 15)]).toEqual([RED, BLUE])
})

it('an axis its overflow closes does not pan', async () => {
  const wide = <View className="ss-wide" />
  // Hidden along x: the content is 500 wide in a scroll view of 200.
  const x = await mount('ss-lock-x', wide)
  expect([x.state().rangeX, x.state().canX]).toEqual([0, false])
  // Hidden along y: four children of 100 in a scroll view of 100.
  const y = await mount('ss-lock-y')
  expect([y.state().rangeY, y.state().canY]).toEqual([0, false])
  // A class takes the lock off and puts it back.
  await y.result.rerender(
    <View className="ss-wrap ss-below">
      <ScrollView className="ss-s" {...NO_BARS} ref={(r: unknown) => { y.refs.scroll = r }}>
        <View className="ss-c" /><View className="ss-c" /><View className="ss-c" /><View className="ss-c" />
      </ScrollView>
    </View>,
  )
  await waitFor(() => {
    expectRange(y.state().rangeY, 300, y.scale)
    expect(y.state().canY).toBe(true)
  })
})

it('content wider than the scroll view scrolls sideways', async () => {
  const s = await mount('', <View className="ss-wide" />)
  await waitFor(() => {
    expectRange(s.state().rangeX, 300, s.scale)
    expect(s.state().canX).toBe(true)
  })
})

it('sideways under a border and padding: the range is the content less the padding box, to its end', async () => {
  // Border 10, padding 7: a padding box of 180 wide; a child of 500 and the padding, 514.
  let wide: Ref
  const s = await mount('ss-pad', <View className="ss-wide" ref={(r: unknown) => { wide = r as Ref }} />)
  await waitFor(() => expectRange(s.state().rangeX, 514 - 180, s.scale))
  s.scrollTo(10_000, 0)
  expect(s.state().x).toBe(s.state().rangeX)
  // After the platform's own layout pass, which places a scroll view's content (Android).
  await settled()
  const scroll = (s.refs.scroll as Ref)!.getFrameInWindow()
  const child = wide!.getFrameInWindow()
  // The child's end and the padding after it reach the padding box's end (border + padding each snap up to 1 px).
  expect(Math.abs((child.x + child.width + 7) - (scroll.x + scroll.width - 10))).toBeLessThanOrEqual(
    Number.isInteger(s.scale) ? 0.5 : 2 / s.scale,
  )
})

it('the content does not cover the left and right borders while it scrolls sideways', async () => {
  // A child of 500 x 30 under the top border: the left border, the child, the right border, along its row.
  const s = await mount('ss-border', <View className="ss-wide" />)
  await waitFor(() => expect(s.state().rangeX).toBeGreaterThan(150))
  await settled()
  const read = () => [s.at(5, 25), s.at(50, 25), s.at(195, 25)]
  expect(read()).toEqual([RED, BLUE, RED])
  for (const x of [150, 10_000]) {
    s.scrollTo(x, 0)
    expect(read()).toEqual([RED, BLUE, RED])
  }
})

it('content larger on both axes: each axis pans unless its overflow closes it', async () => {
  const big = <View className="ss-big" />
  const expectPans = (
    s: { scale: number; state(): { rangeX: number; canX: boolean; rangeY: number; canY: boolean } },
    wantX: number,
    canX: boolean,
    wantY: number,
    canY: boolean,
  ) => {
    const st = s.state()
    expectRange(st.rangeX, wantX, s.scale)
    expectRange(st.rangeY, wantY, s.scale)
    expect([st.canX, st.canY]).toEqual([canX, canY])
  }
  const both = await mount('', big)
  await waitFor(() => expectPans(both, 300, true, 200, true))
  const x = await mount('ss-lock-y', big)
  await waitFor(() => expectPans(x, 300, true, 0, false))
  const y = await mount('ss-lock-x', big)
  await waitFor(() => expectPans(y, 0, false, 200, true))
})

it('a press in a row scrolled sideways lands on the cell under it', async () => {
  const cells: unknown[] = []
  const s = await mount(
    'ss-row',
    [0, 1, 2, 3, 4].map((i) => <View key={i} className="ss-cell" ref={(r: unknown) => { cells[i] = r }} />),
  )
  await waitFor(() => expectRange(s.state().rangeX, 300, s.scale))
  s.scrollTo(150, 0)
  expect(s.state().x).toBe(snapOffset(150, s.scale))
  // The scroll is over: a scroll that starts ends a press, and the platform reports this one with its next frame.
  await settled()
  // 60 from the scroll view's left is 210 of the row: the third cell. 160 is 310: the fourth.
  if (probe.press(s.refs.wrap as never, 60, 15, true)) {
    // Android: a press through the window; the pressed cell is `:active`, its neighbor is not.
    await waitFor(() => expect([s.at(60, 15), s.at(160, 15)]).toEqual([RED, BLUE]))
    probe.press(s.refs.wrap as never, 60, 15, false)
    await waitFor(() => expect([s.at(60, 15), s.at(160, 15)]).toEqual([BLUE, BLUE]))
    // A sideways scroll that starts under a press ends it, before the finger lifts.
    probe.press(s.refs.wrap as never, 60, 15, true)
    await waitFor(() => expect(s.at(60, 15)).toBe(RED))
    s.scrollTo(100, 0)
    await waitFor(() => expect([s.at(10, 15), s.at(110, 15)]).toEqual([BLUE, BLUE]))
    probe.press(s.refs.wrap as never, 60, 15, false)
  } else {
    // iOS: where UIKit's hit test gives the press.
    expect(probe.hit(s.refs.wrap as never, 60, 15, cells as never)).toBe(2)
    expect(probe.hit(s.refs.wrap as never, 160, 15, cells as never)).toBe(3)
  }
})

it("NitroUI's own ScrollView with a border: where its content starts", async () => {
  // NitroUI's components only (their `layout` and `style` props): what the platform's scroll view does with a
  // border by itself, for docs/internals/NITRO-UI.md.
  let scroll: Ref
  let first: Ref
  await render(
    <NitroView layout={{ width: 200, height: 100, marginTop: 120 }}>
      <NitroScrollView layout={{ borderWidth: 10 }} style={{ borderWidth: 10, borderColor: 0xff0000ff }} ref={(r: unknown) => { scroll = r as Ref }}>
        <NitroScrollViewContent>
          <NitroView layout={{ height: 300 }} style={{ backgroundColor: 0x0000ffff }} ref={(r: unknown) => { first = r as Ref }} />
        </NitroScrollViewContent>
      </NitroScrollView>
    </NitroView>,
  )
  await waitFor(() => expect(first).toBeDefined())
  await settled()
  const s = scroll!.getFrameInWindow()
  const f = first!.getFrameInWindow()
  // Android: the platform's layout pass puts a scroll view's content at its corner, over the border (NitroUI sets no
  // padding for its border; docs/internals/NITRO-UI.md). nucss's `ScrollView` is told its border (`ScrollBox.kt`), so the
  // test above holds on both. When this one fails on Android, NitroUI places the content itself.
  expect([Math.round(f.x - s.x), Math.round(f.y - s.y)]).toEqual(ios ? [10, 10] : [0, 0])
  // The range: 300 of content in a padding box of 80 is 220 in CSS. NitroUI's is short by the far border on iOS (its
  // content size ends where the content ends, under that border) and by both borders on Android.
  const rangeY = (probe.scrollState(scroll as never) as number[])[3]!
  const scale = (JSON.parse(probe.read(scroll as never)) as { pixelScale?: number }).pixelScale ?? 1
  expectRange(rangeY, ios ? 210 : 200, scale)
})

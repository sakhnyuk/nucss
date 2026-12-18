// The paint app tests: what the engine sends reaches the views (values read back from UIKit / Android views with
// the probe, in conformance/css/values.ts's form). Chrome's values for the same rules: conformance/css/paint-chrome.ts.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { Text, TextInput, View } from '@nucss/nitro-ui'
import { useEffect, useState } from 'react'
import { Platform } from 'nitro-ui-core'
import { CssProbe } from '@nucss/bench'
import { differences, fromBrowser, fromNative, nativeFrame, show, type NativeLayer, type NativeView, type Values } from '../../conformance/css/values'
import { redExtent, underline } from '../../conformance/css/lines'
import './paint-probe.css'

const probe = new CssProbe()
const read = (view: unknown): NativeView => JSON.parse(probe.read(view as never)) as NativeView
const values = (v: NativeView): Values => fromNative(v, false)
/**
 * Chrome's computed values (`getComputedStyle` strings, conformance/css/paint-chrome.ts) of a box of `width` x `height`
 * against what the view holds, for the properties named.
 */
function expectValues(label: string, actual: Values, chrome: Record<string, string>, size: [number, number]): void {
  const expected = fromBrowser({ style: chrome, width: size[0], height: size[1], text: false })
  const picked: Values = {}
  const named: Values = {}
  for (const name of Object.keys(chrome)) {
    if (actual[name] !== undefined) picked[name] = actual[name]!
    if (expected[name] !== undefined) named[name] = expected[name]!
  }
  const diff = differences(named, picked)
  console.log(`${label}: ${Object.keys(chrome).map((n) => `${n} ${show(picked[n])}`).join(', ')}`)
  expect(diff.map((d) => `${d.property}: Chrome ${show(d.expected)}, view ${show(d.actual)}`)).toEqual([])
}

it('light-dark() follows the element’s color-scheme, not the app’s (light app)', async () => {
  let root: unknown
  await render(
    <View ref={(r: unknown) => { root = r }}>
      <View className="np-ld">
        <View className="np-ld-child" />
        <View className="np-ld-light" />
      </View>
    </View>,
  )
  await waitFor(() => expect(root).toBeDefined())
  await new Promise((r) => setTimeout(r, 200))
  const ld = read(root).children![0]!
  expectValues('.np-ld', values(ld), { 'background-color': 'rgb(0, 0, 0)' }, [20, 20])
  expectValues('.np-ld-child', values(ld.children![0]!), { 'background-color': 'rgb(0, 0, 0)' }, [10, 10])
  expectValues('.np-ld-light', values(ld.children![1]!), { 'background-color': 'rgb(255, 255, 255)' }, [10, 10])
})

it('a TextInput draws the author’s border and radius', async () => {
  let root: unknown
  await render(
    <View ref={(r: unknown) => { root = r }}>
      <TextInput className="np-input" placeholder="x" />
    </View>,
  )
  await waitFor(() => expect(root).toBeDefined())
  await new Promise((r) => setTimeout(r, 300))
  // Chrome 158, the same rule on an <input>: getComputedStyle.
  expectValues(
    '.np-input',
    values(read(root).children![0]!),
    {
      'background-color': 'rgb(254, 240, 138)',
      ...Object.fromEntries(
        ['top', 'right', 'bottom', 'left'].flatMap((side) => [
          [`border-${side}-width`, '2px'],
          [`border-${side}-style`, 'solid'],
          [`border-${side}-color`, 'rgb(239, 68, 68)'],
        ]),
      ),
      ...Object.fromEntries(['top-left', 'top-right', 'bottom-right', 'bottom-left'].map((c) => [`border-${c}-radius`, '6px'])),
    },
    [300, 44],
  )
})

/** One device pixel in points: a size on a fractional density's pixel grid is within it of the size laid out. */
const onePixel = (view: unknown): number => 1 / read(view).pixelScale!

function Grow({ onRoot }: { onRoot(r: unknown): void }) {
  const [open, setOpen] = useState(false)
  useEffect(() => {
    const t = setTimeout(() => setOpen(true), 300)
    return () => clearTimeout(t)
  }, [])
  return (
    <View ref={onRoot as never}>
      <View className={open ? 'np-grow np-open' : 'np-grow'}>
        <View className="np-100" />
      </View>
    </View>
  )
}

it('height: 0 → auto with interpolate-size: allow-keywords is in between halfway (Chrome: 50 at 500 ms)', async () => {
  let root: unknown
  await render(<Grow onRoot={(r) => { root = r }} />)
  await waitFor(() => expect(root).toBeDefined())
  // Real time on a running app: about halfway, then the end.
  await new Promise((r) => setTimeout(r, 300 + 500))
  const half = nativeFrame(read(root).children![0]!)[3]
  await new Promise((r) => setTimeout(r, 700))
  const end = nativeFrame(read(root).children![0]!)[3]
  console.log(`height halfway ${half}, at the end ${end}`)
  expect(half).toBeGreaterThan(25)
  expect(half).toBeLessThan(75)
  expect(Math.abs(end - 100)).toBeLessThanOrEqual(onePixel(root))
})

function GrowInside({ wrap, onRoot }: { wrap: string; onRoot(r: unknown): void }) {
  const [open, setOpen] = useState(false)
  useEffect(() => {
    const t = setTimeout(() => setOpen(true), 300)
    return () => clearTimeout(t)
  }, [])
  return (
    <View className="np-wrap-block" ref={onRoot as never}>
      <View className={wrap}>
        <View className={open ? 'np-grow np-open' : 'np-grow'}>
          <View className="np-100" />
        </View>
      </View>
    </View>
  )
}

for (const wrap of ['np-wrap-block', 'np-wrap-col']) {
  it(`height: 0 → auto inside a parent without a height (${wrap}): the box and its parent in between halfway (Chrome: both 50 at 500 ms)`, async () => {
    let root: unknown
    await render(<GrowInside wrap={wrap} onRoot={(r) => { root = r }} />)
    await waitFor(() => expect(root).toBeDefined())
    const heights = () => {
      const parent = read(root).children![0]!
      return [nativeFrame(parent.children![0]!)[3], nativeFrame(parent)[3]]
    }
    await new Promise((r) => setTimeout(r, 300 + 500))
    const [half, parentHalf] = heights()
    await new Promise((r) => setTimeout(r, 700))
    const [end, parentEnd] = heights()
    console.log(`${wrap}: height halfway ${half} (parent ${parentHalf}), at the end ${end} (parent ${parentEnd})`)
    expect(half).toBeGreaterThan(25)
    expect(half).toBeLessThan(75)
    // The parent takes the box's height at every frame (it held 100 before the fix)
    expect(Math.abs(parentHalf - half)).toBeLessThanOrEqual(onePixel(root))
    expect([end, parentEnd].map((h) => Math.abs(h - 100) <= onePixel(root))).toEqual([true, true])
  })
}

/** A pixel as `0xAARRGGBB` matches Chrome's over a white page: the same color within 16 a channel, or (Chrome white) nothing drawn. */
function samePixel(view: number, chrome: number): boolean {
  if (chrome === 0xffffffff && (view >>> 24) < 16) return true
  return [24, 16, 8, 0].every((s) => Math.abs(((view >>> s) & 0xff) - ((chrome >>> s) & 0xff)) <= 16)
}

// In a Debug app an SVG comes from the resources the app build packaged (NitroUI's rule, docs/FONTS-AND-IMAGES.md
// "Images"): these are the gallery's own (bench/src/gallery/css/10-paint.css: css/check.svg and the dots data: SVG), so the app
// build ships them.
it('images in CSS: a mask of an SVG shipped with the app (the kit’s icon) and a repeated data: SVG background, pixels as Chrome', async () => {
  let icon: unknown
  let bg: unknown
  await render(
    <View>
      <View className="np-icon-big" ref={(r: unknown) => { icon = r }} />
      <View className="np-bg" ref={(r: unknown) => { bg = r }} />
    </View>,
  )
  await waitFor(() => expect(icon).toBeDefined())
  // The images load asynchronously: wait until both the mask SVG and background-image SVG have arrived.
  await waitFor(() => expect(probe.sample(icon as never, 24, 45) >>> 24).toBeGreaterThan(200), { timeout: 3000 })
  await waitFor(() => expect(samePixel(probe.sample(bg as never, 6, 6) >>> 0, 0xffff9f0a)).toBe(true), { timeout: 3000 })
  // Chrome 158, the same CSS (conformance/css/paint-chrome.ts images/*).
  const cases: [unknown, [number, number][], number[]][] = [
    [icon, [[24, 45], [38, 30], [5, 5], [60, 60]], [0xffff0000, 0xffff0000, 0xffffffff, 0xffffffff]],
    [bg, [[6, 6], [1, 1], [18, 6], [6, 18], [11, 11]], [0xffff9f0a, 0xffffffff, 0xffff9f0a, 0xffff9f0a, 0xffffffff]],
  ]
  for (const [view, points, chrome] of cases) {
    const got = points.map(([x, y]) => probe.sample(view as never, x, y) >>> 0)
    console.log(`pixels ${got.map((c) => c.toString(16)).join(' ')} (Chrome ${chrome.map((c) => c.toString(16)).join(' ')})`)
    expect(got.map((c, i) => samePixel(c, chrome[i]!))).toEqual(chrome.map(() => true))
  }
})

it('gradients of each kind draw their colors where Chrome does: linear, radial, conic (pixels)', async () => {
  let linear: unknown
  let radial: unknown
  let conic: unknown
  await render(
    <View>
      <View className="np-grad-linear" ref={(r: unknown) => { linear = r }} />
      <View className="np-grad-radial" ref={(r: unknown) => { radial = r }} />
      <View className="np-grad-conic" ref={(r: unknown) => { conic = r }} />
    </View>,
  )
  await waitFor(() => expect(conic).toBeDefined())
  await new Promise((r) => setTimeout(r, 200))
  // Chrome 158, the same CSS (conformance/css/paint-chrome.ts gradients/*).
  const cases: [unknown, [number, number][], number[]][] = [
    [linear, [[5, 10], [25, 10], [35, 10], [55, 10]], [0xffff0000, 0xffff0000, 0xff0000ff, 0xff0000ff]],
    [radial, [[30, 20], [34, 24], [30, 5], [5, 5], [55, 35]], [0xffff0000, 0xffff0000, 0xff0000ff, 0xff0000ff, 0xff0000ff]],
    [conic, [[30, 10], [10, 10], [10, 30], [30, 30]], [0xffff0000, 0xff0000ff, 0xff0000ff, 0xff0000ff]],
  ]
  for (const [view, points, chrome] of cases) {
    const got = points.map(([x, y]) => probe.sample(view as never, x, y) >>> 0)
    console.log(`gradient pixels ${got.map((c) => c.toString(16)).join(' ')} (Chrome ${chrome.map((c) => c.toString(16)).join(' ')})`)
    expect(got.map((c, i) => samePixel(c, chrome[i]!))).toEqual(chrome.map(() => true))
  }
})

it('a linear gradient at an angle runs at that angle in the box’s pixels on a wide box, as Chrome: a hard edge, and Oklab sky to emerald (pixels)', async () => {
  let wide: unknown
  let oklab: unknown
  await render(
    <View>
      <View className="np-grad-angle" ref={(r: unknown) => { wide = r }} />
      <View className="np-grad-angle-oklab" ref={(r: unknown) => { oklab = r }} />
    </View>,
  )
  await waitFor(() => expect(oklab).toBeDefined())
  await new Promise((r) => setTimeout(r, 200))
  // Chrome 158, the same CSS (conformance/css/paint-chrome.ts gradients/linear-angle-*).
  const cases: [string, unknown, [number, number][], number[]][] = [
    ['hard edge', wide, [[100, 10], [20, 40], [150, 24], [236, 38], [316, 8], [186, 24]],
      [0xffff0000, 0xffff0000, 0xffff0000, 0xff0000ff, 0xff0000ff, 0xff0000ff]],
    ['oklab', oklab, [[10, 24], [90, 24], [168, 24], [246, 24], [326, 24], [168, 4], [168, 44]],
      [0xff00bef7, 0xff00c4e1, 0xff00c9cc, 0xff00ceb5, 0xff00d29d, 0xff00cbc6, 0xff00c8d1]],
  ]
  const results = cases.map(([name, view, points, chrome]) => {
    const got = points.map(([x, y]) => probe.sample(view as never, x, y) >>> 0)
    console.log(`angle ${name} ${got.map((c) => c.toString(16)).join(' ')} (Chrome ${chrome.map((c) => c.toString(16)).join(' ')})`)
    return [name, got.map((c, i) => samePixel(c, chrome[i]!))]
  })
  expect(results).toEqual(cases.map(([name, , chrome]) => [name, chrome.map(() => true)]))
})

it('repeating gradients draw every period with hard edges, as Chrome: 1px lines every 64px down 960px, a short period, a fractional one, 45deg stripes (pixels)', async () => {
  let tall: unknown
  let short: unknown
  let frac: unknown
  let angle: unknown
  await render(
    <View>
      <View className="np-rep-short" ref={(r: unknown) => { short = r }} />
      <View className="np-rep-frac" ref={(r: unknown) => { frac = r }} />
      <View className="np-rep-angle" ref={(r: unknown) => { angle = r }} />
      <View className="np-rep-tall" ref={(r: unknown) => { tall = r }} />
    </View>,
  )
  await waitFor(() => expect(tall).toBeDefined())
  await new Promise((r) => setTimeout(r, 200))
  // Chrome 158, the same CSS (conformance/css/paint-chrome.ts gradients/repeating-*).
  const cases: [string, unknown, [number, number][], number[]][] = [
    ['tall', tall, [[20, 0], [20, 1], [20, 30], [20, 64], [20, 65], [20, 128], [20, 256], [20, 704], [20, 896], [20, 950]],
      [0xffff0000, 0xffffffff, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffff0000, 0xffff0000, 0xffff0000, 0xffffffff]],
    ['short', short, [[0, 5], [1, 5], [2, 5], [3, 5], [36, 5], [38, 5], [39, 5]],
      [0xffff0000, 0xffff0000, 0xff0000ff, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xff0000ff]],
    ['fractional', frac, [[0, 5], [1, 5], [3, 5], [4, 5], [35, 5], [36, 5], [38, 5], [39, 5]],
      [0xffff0000, 0xffff0000, 0xff0000ff, 0xff0000ff, 0xffff0000, 0xffff0000, 0xff0000ff, 0xff0000ff]],
    ['angle', angle, [[20, 22], [12, 4], [26, 30], [22, 20], [35, 32], [4, 36]],
      [0xffff0000, 0xffff0000, 0xffff0000, 0xff0000ff, 0xff0000ff, 0xff0000ff]],
  ]
  for (const [name, view, points, chrome] of cases) {
    const got = points.map(([x, y]) => probe.sample(view as never, x, y) >>> 0)
    console.log(`repeating ${name} ${got.map((c) => c.toString(16)).join(' ')} (Chrome ${chrome.map((c) => c.toString(16)).join(' ')})`)
    expect([name, got.map((c, i) => samePixel(c, chrome[i]!))]).toEqual([name, chrome.map(() => true)])
  }
})

it('repeating radial and conic gradients draw every period with hard edges, as Chrome: thin rings and rays, short and fractional periods (pixels)', async () => {
  const refs: Record<string, unknown> = {}
  const names = ['rings', 'rings-short', 'rings-frac', 'rays', 'rays-short', 'rays-frac']
  await render(
    <View>
      {names.map((n) => (
        <View key={n} className={`np-rep-${n}`} ref={(r: unknown) => { refs[n] = r }} />
      ))}
    </View>,
  )
  await waitFor(() => expect(refs['rays-frac']).toBeDefined())
  await new Promise((r) => setTimeout(r, 200))
  // Chrome 158, the same CSS (conformance/css/paint-chrome.ts gradients/repeating-rings*, -rays*).
  const cases: [string, [number, number][], number[]][] = [
    ['rings', [[0, 0], [16, 0], [8, 0], [160, 0], [176, 0], [170, 0]], [0xffff0000, 0xffff0000, 0xffffffff, 0xffff0000, 0xffff0000, 0xffffffff]],
    ['rings-short', [[0, 0], [1, 0], [2, 0], [3, 0], [36, 0], [38, 0]], [0xffff0000, 0xffff0000, 0xff0000ff, 0xff0000ff, 0xffff0000, 0xff0000ff]],
    ['rings-frac', [[0, 0], [1, 0], [3, 0], [4, 0], [35, 0], [36, 0], [38, 0], [39, 0]], [0xffff0000, 0xffff0000, 0xff0000ff, 0xff0000ff, 0xffff0000, 0xffff0000, 0xff0000ff, 0xff0000ff]],
    ['rays', [[101, 9], [117, 11], [107, 10], [98, 189], [85, 11], [92, 10]], [0xffff0000, 0xffff0000, 0xffffffff, 0xffff0000, 0xffff0000, 0xffffffff]],
    ['rays-short', [[107, 10], [123, 13], [92, 189], [76, 186]], [0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff]],
    ['rays-frac', [[105, 10], [117, 11], [94, 189], [82, 188]], [0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff]],
  ]
  const results = cases.map(([name, points, chrome]) => {
    const got = points.map(([x, y]) => probe.sample(refs[name] as never, x, y) >>> 0)
    console.log(`repeating ${name} ${got.map((c) => c.toString(16)).join(' ')} (Chrome ${chrome.map((c) => c.toString(16)).join(' ')})`)
    return [name, got.map((c, i) => samePixel(c, chrome[i]!))]
  })
  expect(results).toEqual(cases.map(([name, , chrome]) => [name, chrome.map(() => true)]))
})

it('repeating tiles of a third of a row keep their pattern to the last device pixel on the right and at the bottom, as Chrome at 3x: stripes and wedges (pixels)', async () => {
  let stripes: unknown
  let wedges: unknown
  await render(
    <View>
      <View className="np-rep-row">
        <View className="np-rep-cell np-rep-stripes" ref={(r: unknown) => { stripes = r }} />
        <View className="np-rep-cell np-rep-wedges" ref={(r: unknown) => { wedges = r }} />
        <View className="np-rep-cell" />
      </View>
    </View>,
  )
  await waitFor(() => expect(wedges).toBeDefined())
  await new Promise((r) => setTimeout(r, 200))
  // Chrome's points at 106.5 are in the last device pixel of a cell of 320/3 px at 3 device pixels a px. Here: the
  // last device pixel of each view's own frame (a frame may be snapped to whole points: 107 or 106), at its start —
  // iOS's probe reads the pixel that starts at the point, Android's the one the point is in.
  const scale = read(stripes).pixelScale!
  const last = (size: number) => (Math.ceil(size * scale - 1e-6) - 1) / scale + 1e-4 / scale
  const at = (view: unknown, [x, y]: [number, number]): [number, number] => {
    const [, , w, h] = nativeFrame(read(view))
    return [x === 106.5 ? last(w) : x, y === 106.5 ? last(h) : y]
  }
  // Chrome 158 at 3 device pixels a px, the same CSS (conformance/css/paint-chrome.ts gradients/repeating-tile-edges-*).
  const cases: [string, unknown, [number, number][], number[]][] = [
    ['stripes', stripes, [[106.5, 10.5], [106.5, 19.5], [106.5, 30.5], [106.5, 41.5], [106.5, 53.5], [106.5, 64.5], [106.5, 75.5], [106.5, 87.5], [10.5, 106.5], [19.5, 106.5], [30.5, 106.5], [41.5, 106.5], [53.5, 106.5], [64.5, 106.5], [75.5, 106.5], [87.5, 106.5]],
      [0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff]],
    ['wedges', wedges, [[106.5, 10.5], [106.5, 19.5], [106.5, 28.5], [106.5, 41.5], [106.5, 50.5], [106.5, 59.5], [106.5, 69.5], [106.5, 78.5], [106.5, 87.5], [10.5, 106.5], [19.5, 106.5], [28.5, 106.5], [41.5, 106.5], [50.5, 106.5], [59.5, 106.5], [69.5, 106.5], [78.5, 106.5], [87.5, 106.5]],
      [0xff0000ff, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xff0000ff, 0xffff0000, 0xffff0000, 0xffff0000, 0xff0000ff, 0xffff0000, 0xffff0000, 0xff0000ff, 0xffff0000, 0xffff0000, 0xff0000ff]],
  ]
  const results = cases.map(([name, view, points, chrome]) => {
    const got = points.map((p) => probe.sample(view as never, ...at(view, p)) >>> 0)
    console.log(`tile edges ${name} ${nativeFrame(read(view)).slice(2).join('x')}: ${got.map((c) => c.toString(16)).join(' ')} (Chrome ${chrome.map((c) => c.toString(16)).join(' ')})`)
    return [name, got.map((c, i) => samePixel(c, chrome[i]!))]
  })
  expect(results).toEqual(cases.map(([name, , , chrome]) => [name, chrome.map(() => true)]))
})

it('repeating gradients of many thin periods draw each one, as Chrome: 120 ticks of 1deg around, 150 lines of 1px across (pixels)', async () => {
  let ticks: unknown
  let comb: unknown
  await render(
    <View>
      <View className="np-rep-comb" ref={(r: unknown) => { comb = r }} />
      <View className="np-rep-ticks" ref={(r: unknown) => { ticks = r }} />
    </View>,
  )
  await waitFor(() => expect(ticks).toBeDefined())
  await new Promise((r) => setTimeout(r, 200))
  // Chrome 158, the same CSS (conformance/css/paint-chrome.ts gradients/repeating-many-*).
  const cases: [string, unknown, [number, number][], number[]][] = [
    ['ticks', ticks, [[181.5, 10.5], [185.5, 10.5], [242.5, 21.5], [246.5, 23.5], [323.5, 88.5], [325.5, 92.5], [349.5, 190.5], [349.5, 194.5], [305.5, 294.5], [302.5, 298.5], [196.5, 349.5], [191.5, 349.5], [86.5, 321.5], [82.5, 319.5], [13.5, 213.5], [12.5, 209.5], [29.5, 101.5], [31.5, 97.5], [120.5, 20.5], [124.5, 19.5], [172.5, 10.5], [177.5, 10.5]],
      [0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff]],
    ['lines', comb, [[0.5, 10], [1.5, 10], [2.5, 10], [3.5, 10], [56.5, 10], [57.5, 10], [148.5, 10], [149.5, 10], [262.5, 10], [263.5, 10], [298.5, 10], [299.5, 10]],
      [0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff]],
  ]
  const results = cases.map(([name, view, points, chrome]) => {
    const got = points.map(([x, y]) => probe.sample(view as never, x, y) >>> 0)
    console.log(`many periods ${name} ${got.map((c) => c.toString(16)).join(' ')} (Chrome ${chrome.map((c) => c.toString(16)).join(' ')})`)
    return [name, got.map((c, i) => samePixel(c, chrome[i]!))]
  })
  expect(results).toEqual(cases.map(([name, , , chrome]) => [name, chrome.map(() => true)]))
})

it('a repeating conic gradient that interpolates in Oklab draws every thin band in its own color, as Chrome: 120 ticks of 1deg around, colors in oklch() (pixels)', async () => {
  let ticks: unknown
  await render(<View className="np-rep-ticks-oklab" ref={(r: unknown) => { ticks = r }} />)
  await waitFor(() => expect(ticks).toBeDefined())
  await new Promise((r) => setTimeout(r, 200))
  // Chrome 158, the same CSS (conformance/css/paint-chrome.ts gradients/repeating-many-ticks-oklab): the points of
  // the sRGB ticks above, inside a tick (red) and between two (white).
  const points: [number, number][] = [[181.5, 10.5], [185.5, 10.5], [242.5, 21.5], [246.5, 23.5], [323.5, 88.5], [325.5, 92.5], [349.5, 190.5], [349.5, 194.5], [305.5, 294.5], [302.5, 298.5], [196.5, 349.5], [191.5, 349.5], [86.5, 321.5], [82.5, 319.5], [13.5, 213.5], [12.5, 209.5], [29.5, 101.5], [31.5, 97.5], [120.5, 20.5], [124.5, 19.5], [172.5, 10.5], [177.5, 10.5]]
  const chrome = [0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff, 0xffff0000, 0xffffffff]
  const got = points.map(([x, y]) => probe.sample(ticks as never, x, y) >>> 0)
  console.log(`many periods ticks-oklab ${got.map((c) => c.toString(16)).join(' ')} (Chrome ${chrome.map((c) => c.toString(16)).join(' ')})`)
  expect(got.map((c, i) => samePixel(c, chrome[i]!))).toEqual(chrome.map(() => true))
})

it('repeating conic gradients match Chrome across non-dividing periods, smooth Oklab, premultiplied alpha and 720 bands (pixels)', async () => {
  let nondiv: unknown
  let smooth: unknown
  let alpha: unknown
  let titanium: unknown
  await render(
    <View>
      <View className="np-rep-conic-nondiv" ref={(r: unknown) => { nondiv = r }} />
      <View className="np-rep-conic-oklab-smooth" ref={(r: unknown) => { smooth = r }} />
      <View className="np-rep-conic-alpha" ref={(r: unknown) => { alpha = r }} />
      <View className="np-rep-conic-titanium" ref={(r: unknown) => { titanium = r }} />
    </View>,
  )
  await waitFor(() => expect(titanium).toBeDefined())
  await new Promise((r) => setTimeout(r, 200))
  // Chrome 158 (conformance/css/paint-chrome.ts gradients/repeating-conic-*).
  const cases: [string, unknown, [number, number][], number[]][] = [
    ['nondiv', nondiv, [[152, 39], [163, 50], [141, 31], [129, 26]], [0xffff0000, 0xff0000ff, 0xffff0000, 0xff0000ff]],
    ['oklab-smooth', smooth, [[107, 20], [121, 23], [157, 43], [134, 27]], [0xffd58685, 0xffa996b4, 0xffaa96b3, 0xff75a0de]],
    ['alpha', alpha, [[110, 21], [131, 26], [90, 179], [69, 174]], [0xff808000, 0xff00ff00, 0xff808000, 0xff00ff00]],
    ['titanium', titanium, [[50, 108], [50, 105], [50, 101], [50, 98]], [0xffbbbec1, 0xffa2a5a8, 0xffbbbec1, 0xffa1a4a8]],
  ]
  const results = cases.map(([name, view, points, chrome]) => {
    const got = points.map(([x, y]) => probe.sample(view as never, x, y) >>> 0)
    console.log(`repeating-conic ${name} ${got.map((c) => c.toString(16)).join(' ')} (Chrome ${chrome.map((c) => c.toString(16)).join(' ')})`)
    return [name, got.map((c, i) => samePixel(c, chrome[i]!))]
  })
  expect(results).toEqual(cases.map(([name, , , chrome]) => [name, chrome.map(() => true)]))
})

it('mask-image compositing (intersect, subtract, exclude), luminance mode and live updates match Chrome (pixels)', async () => {
  let notches: unknown
  let subtract: unknown
  let exclude: unknown
  let luminance: unknown
  let update: (s: { moved: boolean; alt: boolean }) => void = () => {}
  function LiveMask() {
    const [state, setState] = useState({ moved: false, alt: false })
    update = setState
    return (
      <View>
        <View className="np-mask-stage" ref={(r: unknown) => { notches = r }}>
          <View className={state.alt ? 'np-mask-notches np-mask-alt' : 'np-mask-notches'}>
            <View className={state.moved ? 'np-mask-child np-mask-child-moved' : 'np-mask-child'} />
          </View>
        </View>
        <View className="np-mask-stage" ref={(r: unknown) => { subtract = r }}>
          <View className="np-mask-subtract" />
        </View>
        <View className="np-mask-stage" ref={(r: unknown) => { exclude = r }}>
          <View className="np-mask-exclude" />
        </View>
        <View className="np-mask-stage" ref={(r: unknown) => { luminance = r }}>
          <View className="np-mask-luminance" />
        </View>
      </View>
    )
  }
  await render(<LiveMask />)
  await waitFor(() => expect(luminance).toBeDefined())
  await new Promise((r) => setTimeout(r, 200))
  // Chrome 158 (conformance/css/paint-chrome.ts mask/*).
  const cases: [string, unknown, [number, number][], number[]][] = [
    ['notches', notches, [[5, 50], [115, 50], [60, 50], [15, 15]], [0xffffffff, 0xffffffff, 0xffff0000, 0xff0000ff]],
    ['subtract', subtract, [[30, 30], [30, 80], [80, 30], [80, 80]], [0xffffffff, 0xff0000ff, 0xffffffff, 0xffffffff]],
    ['exclude', exclude, [[30, 30], [30, 80], [80, 30], [80, 80]], [0xffffffff, 0xff008000, 0xff008000, 0xffffffff]],
    ['luminance', luminance, [[15, 20], [50, 20], [85, 20]], [0xffff0000, 0xffffffff, 0xffffffff]],
  ]
  for (const [name, view, points, chrome] of cases) {
    const got = points.map(([x, y]) => probe.sample(view as never, x, y) >>> 0)
    console.log(`mask ${name} ${got.map((c) => c.toString(16)).join(' ')} (Chrome ${chrome.map((c) => c.toString(16)).join(' ')})`)
    expect(got.map((c, i) => samePixel(c, chrome[i]!))).toEqual(chrome.map(() => true))
  }
  // Child moves inside masked container: notches remain intact, child appears at its new x.
  update({ moved: true, alt: false })
  await new Promise((r) => setTimeout(r, 200))
  const afterMove = ([[5, 50], [115, 50], [15, 15], [55, 15]] as [number, number][]).map(([x, y]) => probe.sample(notches as never, x, y) >>> 0)
  expect(afterMove.map((c, i) => samePixel(c, [0xffffffff, 0xffffffff, 0xffff0000, 0xff0000ff][i]!))).toEqual([true, true, true, true])
  // Switching the mask class invalidates the cached mask immediately: left half cleared, right half red.
  update({ moved: true, alt: true })
  await new Promise((r) => setTimeout(r, 200))
  const afterAlt = ([[20, 50], [100, 50]] as [number, number][]).map(([x, y]) => probe.sample(notches as never, x, y) >>> 0)
  expect(afterAlt.map((c, i) => samePixel(c, [0xffffffff, 0xffff0000][i]!))).toEqual([true, true])
})

it('filter: drop-shadow() matches Chrome on masked notches, updates dynamically without stale silhouettes, respects same-element masks and scheme changes (pixels)', async () => {
  let maskedStage: unknown
  let dynStage: unknown
  let sameMaskStage: unknown
  let schemeStage: unknown
  let setInnerMoved: (v: boolean) => void = () => {}
  let setDynMode: (m: 'start' | 'moved' | 'hidden') => void = () => {}
  let setDark: (v: boolean) => void = () => {}

  function DropShadowTests() {
    const [innerMoved, _setInnerMoved] = useState(false)
    const [dynMode, _setDynMode] = useState<'start' | 'moved' | 'hidden'>('start')
    const [dark, _setDark] = useState(false)
    setInnerMoved = _setInnerMoved
    setDynMode = _setDynMode
    setDark = _setDark
    const dynClass = dynMode === 'moved'
      ? 'np-ds-dyn-child np-ds-dyn-child-moved'
      : dynMode === 'hidden'
        ? 'np-ds-dyn-child np-ds-dyn-child-hidden'
        : 'np-ds-dyn-child'
    return (
      <View>
        <View className="np-ds-stage" ref={(r: unknown) => { maskedStage = r }}>
          <View className="np-ds-wrap">
            <View className="np-ds-card">
              <View className={innerMoved ? 'np-ds-inner np-ds-inner-alt' : 'np-ds-inner'} />
            </View>
          </View>
        </View>
        <View className="np-ds-stage" ref={(r: unknown) => { dynStage = r }}>
          <View className="np-ds-dyn-wrap">
            <View className={dynClass} />
          </View>
        </View>
        <View className="np-ds-stage" ref={(r: unknown) => { sameMaskStage = r }}>
          <View className="np-ds-same-mask" />
        </View>
        <View className="np-ds-stage" ref={(r: unknown) => { schemeStage = r }}>
          <View className={dark ? 'np-ds-scheme np-ds-scheme-dark' : 'np-ds-scheme'} />
        </View>
      </View>
    )
  }

  await render(<DropShadowTests />)
  await waitFor(() => expect(schemeStage).toBeDefined())
  await new Promise((r) => setTimeout(r, 200))

  // 1. Masked notches under drop-shadow match Chrome (and stay identical when an inner child inside the opaque barrier changes).
  const notchPts: [number, number][] = [[24, 60], [24, 52], [70, 106], [70, 125]]
  const notchChrome = [0xffffffff, 0xff000000, 0xff000000, 0xffffffff]
  const notch1 = notchPts.map(([x, y]) => probe.sample(maskedStage as never, x, y) >>> 0)
  expect(notch1.map((c, i) => samePixel(c, notchChrome[i]!))).toEqual([true, true, true, true])
  type DropShadowInfo = {
    dropShadowPath?: string
    dropShadowAnalyticalDraws?: number
    dropShadowAnalyticalBlurs?: number
    dropShadowDynamicDraws?: number
  }
  const wrapBefore = read(maskedStage).children![0]! as unknown as DropShadowInfo
  if (Platform.OS === 'android') {
    expect(wrapBefore.dropShadowPath).toBe('analytical')
    expect(wrapBefore.dropShadowAnalyticalDraws).toBeGreaterThan(0)
    expect(wrapBefore.dropShadowAnalyticalBlurs).toBe(1)
  }
  setInnerMoved(true)
  await new Promise((r) => setTimeout(r, 150))
  const notch2 = notchPts.map(([x, y]) => probe.sample(maskedStage as never, x, y) >>> 0)
  expect(notch2.map((c, i) => samePixel(c, notchChrome[i]!))).toEqual([true, true, true, true])
  if (Platform.OS === 'android') {
    const wrapAfter = read(maskedStage).children![0]! as unknown as DropShadowInfo
    expect(wrapAfter.dropShadowPath).toBe('analytical')
    expect(wrapAfter.dropShadowAnalyticalBlurs).toBe(wrapBefore.dropShadowAnalyticalBlurs)
  }

  // 2. Negative test (no stale shadow silhouette): unclipped child moves right by 60px, then hides (opacity: 0).
  // Child initially at (20..60, 20..60); shadow at (20..60, 36..76) -> (40, 68) is black, (100, 68) is white.
  const dynRead = () => ([[40, 68], [100, 68]] as [number, number][]).map(([x, y]) => probe.sample(dynStage as never, x, y) >>> 0)
  expect(dynRead().map((c, i) => samePixel(c, [0xff000000, 0xffffffff][i]!))).toEqual([true, true])
  if (Platform.OS === 'android') {
    const dynInfo = read(dynStage).children![0]! as unknown as DropShadowInfo
    expect(dynInfo.dropShadowPath).toBe('dynamic')
    expect(dynInfo.dropShadowDynamicDraws).toBeGreaterThan(0)
  }
  setDynMode('moved')
  await new Promise((r) => setTimeout(r, 200))
  // After moving right by 60px, old shadow at (40, 68) MUST be gone (white), new shadow at (100, 68) MUST be black.
  expect(dynRead().map((c, i) => samePixel(c, [0xffffffff, 0xff000000][i]!))).toEqual([true, true])
  setDynMode('hidden')
  await new Promise((r) => setTimeout(r, 200))
  // After hiding child, shadow MUST disappear completely (both white).
  expect(dynRead().map((c, i) => samePixel(c, [0xffffffff, 0xffffffff][i]!))).toEqual([true, true])

  // 3. Same-element drop-shadow + mask-image: mask clips both box and shadow (Chrome: drop-shadow/same-element-mask).
  const samePts: [number, number][] = [[40, 50], [90, 50], [40, 106], [90, 106]]
  const sameChrome = [0xffff0000, 0xffffffff, 0xffffffff, 0xffffffff]
  const sameGot = samePts.map(([x, y]) => probe.sample(sameMaskStage as never, x, y) >>> 0)
  expect(sameGot.map((c, i) => samePixel(c, sameChrome[i]!))).toEqual([true, true, true, true])

  // 4. Transform + color-scheme switch: shadow moves with transform and switches from blue (light) to green (dark).
  const schemePts: [number, number][] = [[50, 40], [50, 80], [50, 100]]
  const lightGot = schemePts.map(([x, y]) => probe.sample(schemeStage as never, x, y) >>> 0)
  expect(lightGot.map((c, i) => samePixel(c, [0xffff0000, 0xff0000ff, 0xffffffff][i]!))).toEqual([true, true, true])
  setDark(true)
  await new Promise((r) => setTimeout(r, 200))
  const darkGot = schemePts.map(([x, y]) => probe.sample(schemeStage as never, x, y) >>> 0)
  expect(darkGot.map((c, i) => samePixel(c, [0xffff0000, 0xff00ff00, 0xffffffff][i]!))).toEqual([true, true, true])
})

it('overflow: hidden clips the children to the padding box with the inner radii: a child never covers the border', async () => {
  let one: unknown
  let sides: unknown
  await render(
    <View>
      <View className="np-clip" ref={(r: unknown) => { one = r }}>
        <View className="np-clip-child" />
      </View>
      <View className="np-clip np-sides" ref={(r: unknown) => { sides = r }}>
        <View className="np-clip-child" />
      </View>
    </View>,
  )
  await waitFor(() => expect(sides).toBeDefined())
  await new Promise((r) => setTimeout(r, 200))
  // Chrome 158, the same CSS (conformance/css/paint-chrome.ts overflow/*): (5, 5) is between the inner arc and the
  // outer one, the border's.
  const cases: [unknown, [number, number][], number[]][] = [
    [one, [[5, 5], [30, 20], [2, 20]], [0xff0000ff, 0xffff0000, 0xff0000ff]],
    [sides, [[5, 5], [30, 20], [30, 48]], [0xff0000ff, 0xffff0000, 0xff0000ff]],
  ]
  for (const [view, points, chrome] of cases) {
    const got = points.map(([x, y]) => probe.sample(view as never, x, y) >>> 0)
    console.log(`clip pixels ${got.map((c) => c.toString(16)).join(' ')} (Chrome ${chrome.map((c) => c.toString(16)).join(' ')})`)
    expect(got.map((c, i) => samePixel(c, chrome[i]!))).toEqual(chrome.map(() => true))
  }
})

it('text-decoration-thickness and text-underline-offset: a 3px line 4px under the baseline (Chrome: the same, by pixels)', async () => {
  let row: unknown
  await render(
    <View className="np-row-start" ref={(r: unknown) => { row = r }}>
      <Text className="np-deco">mmmm</Text>
    </View>,
  )
  await waitFor(() => expect(row).toBeDefined())
  await new Promise((r) => setTimeout(r, 200))
  // The text's row with room under it: the line lies below the text's box, as in Chrome.
  const box = read(row)
  const [, , w] = nativeFrame(box.children![0]!)
  const [, , , h] = nativeFrame(box)
  // Chrome 158 (conformance/css/paint-chrome.ts decoration/thickness-and-offset): [3, 4].
  const got = underline((x, y) => probe.sample(row as never, x, y) >>> 0, w, h, 0.5, 2)
  console.log(`underline thickness ${got[0]}, under the baseline ${got[1]} (Chrome 3, 4)`)
  expect(Math.abs(got[0] - 3)).toBeLessThanOrEqual(0.5)
  expect(Math.abs(got[1] - 4)).toBeLessThanOrEqual(0.75)
})

it('::placeholder: the hint is drawn red at its own size (Chrome: 15 px of red glyphs, within 2)', async () => {
  let field: unknown
  await render(
    <View>
      <TextInput className="np-field" placeholder="Search" ref={(r: unknown) => { field = r }} />
    </View>,
  )
  await waitFor(() => expect(field).toBeDefined())
  await new Promise((r) => setTimeout(r, 300))
  const [, , w, h] = nativeFrame(read(field))
  const extent = redExtent((x, y) => probe.sample(field as never, x, y) >>> 0, w, h, 0.5, 2)
  console.log(`placeholder: red glyphs ${extent} pt high (Chrome 15)`)
  expect(Math.abs(extent - 15)).toBeLessThanOrEqual(2)
})

it('a role color (the system background) follows the element’s color-scheme too: dark in a forced-dark box of a light app', async () => {
  let dark: unknown
  let light: unknown
  await render(
    <View>
      <View className="np-dark-role" ref={(r: unknown) => { dark = r }} />
      <View className="np-light-role" ref={(r: unknown) => { light = r }} />
    </View>,
  )
  await waitFor(() => expect(light).toBeDefined())
  await new Promise((r) => setTimeout(r, 200))
  const luminance = (c: number) => (0.2126 * ((c >>> 16) & 0xff) + 0.7152 * ((c >>> 8) & 0xff) + 0.0722 * (c & 0xff)) / 255
  const [d, l] = [probe.sample(dark as never, 10, 10) >>> 0, probe.sample(light as never, 10, 10) >>> 0]
  console.log(`role background: dark box ${d.toString(16)}, light box ${l.toString(16)}`)
  // Chrome 158: Canvas in color-scheme: dark is dark (#121212), in light white.
  expect(luminance(d)).toBeLessThan(0.25)
  expect(luminance(l)).toBeGreaterThan(0.8)
})

// A box turned in 3D among overlapping siblings: without transform-style: preserve-3d it is flattened into its
// parent's plane (CSS Transforms 2, 3D rendering contexts), so the later box covers it wherever they overlap and no
// part of it cuts through. Core Animation, given the 3D matrix as is, sorts sibling layers by depth: the half that
// comes toward the viewer shows through the box after it, the half that leans away hides behind the box before it.
// Chrome 158 (conformance/css/paint-chrome.ts flat-3d/*): the same points. Android draws a 3D matrix flat by itself
// but not a parent's perspective (docs/PLATFORMS.md): those cases are iOS's. The Android probe draws the views into a
// bitmap in software, which leaves out a view's animation matrix (only the hardware renderer applies it), so there the
// points that the 3D shape alone decides (`shape`) are not read; the points where the boxes overlap are.
const R = 0xffff0000
const B = 0xff0000ff
const W = 0xffffffff
const flatPoints: [number, number][] = [[70, 50], [70, 60], [70, 80], [70, 100], [70, 120], [70, 150], [123, 100], [5, 5]]
/** name, the tilt's class, tilted box first, in a parent with a perspective, Chrome's pixels, the indexes of `shape`. */
const flatCases: [string, string, boolean, boolean, number[], number[]][] = [
  ['its own perspective(), under the next box', 'np-flat-tilt', true, false, [R, R, B, B, B, B, R, W], [6]],
  ['its own perspective(), over the box before it', 'np-flat-tilt', false, false, [B, B, B, R, R, R, W, W], [2]],
  ['the parent’s perspective, under the next box', 'np-flat-tilt-p', true, true, [R, R, B, B, B, B, R, W], []],
]

async function flatPixels(root: unknown, points: [number, number][], chrome: number[], shape: number[] = []): Promise<void> {
  const read = points.map((_, i) => Platform.OS === 'ios' || !shape.includes(i))
  const got = points.map(([x, y], i) => (read[i] ? probe.sample(root as never, x, y) >>> 0 : chrome[i]!))
  console.log(`flat 3d pixels ${got.map((c, i) => (read[i] ? c.toString(16) : '-')).join(' ')} (Chrome ${chrome.map((c) => c.toString(16)).join(' ')})`)
  expect(got.map((c, i) => samePixel(c, chrome[i]!))).toEqual(chrome.map(() => true))
}

for (const [name, tilt, first, parent, chrome, shape] of flatCases) {
  if (parent && Platform.OS !== 'ios') continue
  it(`a box turned in 3D is flat among its siblings: ${name} (pixels as Chrome)`, async () => {
    let root: unknown
    const tilted = <View key="t" className={`np-flat-box np-flat-red ${tilt}`} />
    const plain = <View key="p" className="np-flat-box np-flat-blue" />
    await render(
      <View className={parent ? 'np-flat np-flat-p' : 'np-flat'} ref={(r: unknown) => { root = r }}>
        {first ? [tilted, plain] : [plain, tilted]}
      </View>,
    )
    await waitFor(() => expect(root).toBeDefined())
    await new Promise((r) => setTimeout(r, 300))
    await flatPixels(root, flatPoints, chrome, shape)
  })
}

// The perspective a parent gives a child depends on where the child is: moved 30px up after its first paint (its
// size and the parent's stay), the box is drawn as seen from its new place. Chrome: flat-3d/parent-perspective-moved.
if (Platform.OS === 'ios') {
  it('a box turned in 3D under its parent’s perspective is drawn from where it moved to (pixels as Chrome)', async () => {
    let root: unknown
    let move: () => void = () => {}
    function Moving() {
      const [up, setUp] = useState(false)
      move = () => setUp(true)
      return (
        <View className="np-flat np-flat-p" ref={(r: unknown) => { root = r }}>
          <View className={`np-flat-box np-flat-red np-flat-tilt-p${up ? ' np-flat-up' : ''}`} />
          <View className="np-flat-box np-flat-blue" />
        </View>
      )
    }
    await render(<Moving />)
    await waitFor(() => expect(root).toBeDefined())
    await new Promise((r) => setTimeout(r, 300))
    move()
    await new Promise((r) => setTimeout(r, 300))
    await flatPixels(root, [[70, 13], [70, 17], [70, 60], [70, 100], [5, 5]], [W, R, R, B, W])
  })
}

/** The addresses of the layers the painter draws a view's background images with (`css.box.layers` and below). */
function backgroundLayers(v: NativeView): string[] {
  const out: string[] = []
  const walk = (l: NativeLayer, inside: boolean): void => {
    const here = inside || l.name === 'css.box.layers'
    if (here && l.address !== undefined) out.push(l.address)
    for (const c of l.layers ?? []) walk(c, here)
  }
  walk(v.layer, false)
  return out
}

// A transition ends by drawing the box as its styles say then. The background's styles did not change, so its layers
// stay: drawing 360 conic bands again on the main thread would stall the frames of whatever else moves (the Wallet
// block's titanium card stopped a running margin-top transition for 200 ms that way).
if (Platform.OS === 'ios') {
  it('a transform transition leaves the background’s layers as they are when it ends', async () => {
    let box: unknown
    let turn: () => void = () => {}
    function Box() {
      const [on, setOn] = useState(false)
      turn = () => setOn(true)
      return <View className={`np-redraw${on ? ' np-redraw-on' : ''}`} ref={(r: unknown) => { box = r }} />
    }
    await render(<Box />)
    await waitFor(() => expect(box).toBeDefined())
    await new Promise((r) => setTimeout(r, 300))
    const before = backgroundLayers(read(box))
    turn()
    await new Promise((r) => setTimeout(r, 500))
    const after = read(box)
    console.log(`background layers ${before.length}, kept ${backgroundLayers(after).filter((a) => before.includes(a)).length}`)
    expect(before.length).toBeGreaterThan(0)
    expect(after.layer.transform).not.toEqual([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1])
    expect(backgroundLayers(after)).toEqual(before)
  })
}

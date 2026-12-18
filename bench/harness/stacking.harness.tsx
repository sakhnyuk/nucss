// Stacking in the real app (docs/STACKING.md): where a press lands where views overlap, hit-tested on the platform's
// views (the probe's `hit`: UIKit's `hitTest`, Android's touch dispatch) — the overlaps of the Chrome scenarios
// (conformance/css/scenarios/stacking.ts), and a view React adds to a parent whose children are out of tree order.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { Text, View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import { TapGestureRecognizer } from 'nitro-ui-renderer'
import { useState } from 'react'
import { fromNative, type NativeView } from '../../conformance/css/values'
import './stacking-probe.css'

const probe = new CssProbe()
const refs: Record<string, unknown> = {}
const ref = (name: string) => (r: unknown) => {
  refs[name] = r
}

/** The view a press at (x, y) of `root` lands on, by name among `names`. */
function lands(root: string, x: number, y: number, names: string[]): string | null {
  const i = probe.hit(refs[root] as never, x, y, names.map((n) => refs[n] as never))
  return i < 0 ? null : names[i]!
}

async function expectLands(root: string, names: string[], want: [number, number, string | null][]) {
  await waitFor(() => expect(want.map(([x, y]) => lands(root, x, y, names))).toEqual(want.map(([, , w]) => w)))
}

it('puts a positioned view above later static ones, and orders by z-index', async () => {
  await render(
    <View className="sp-root sp-paper" ref={ref('root')}>
      <View className="sp-a sp-blue" ref={ref('a')} />
      <View className="sp-s" ref={ref('s')} />
      <View className="sp-b sp-z2" ref={ref('z2')} />
      <View className="sp-b sp-z1" ref={ref('z1')} />
      <View className="sp-b" ref={ref('auto')} />
    </View>,
  )
  const names = ['root', 'a', 's', 'z2', 'z1', 'auto']
  // `.sp-s` (static) lies under `.sp-a` (absolute, written first); the `.sp-b` boxes start at y 100.
  await expectLands('root', names, [
    [50, 50, 'a'],
    [50, 175, 'z2'],
    [50, 225, 'z1'],
    [50, 275, 'auto'],
    [250, 50, 'root'],
  ])
  // Android draws into a bitmap (iOS: -1): the absolute view on top, and no shadow beside it (its Z is negative).
  if (probe.sample(refs.root as never, 50, 50) !== -1) {
    expect(probe.sample(refs.root as never, 50, 50)).toBe(0xff0000ff)
    expect(probe.sample(refs.root as never, 104, 50)).toBe(0xffffffff)
    expect(probe.sample(refs.root as never, 104, 104)).toBe(0xffffffff)
  }
})

it('paints items in order-modified document order', async () => {
  await render(
    <View className="sp-flex" ref={ref('flex')}>
      <View className="sp-i sp-late" ref={ref('late')} />
      <View className="sp-i sp-early" ref={ref('early')} />
    </View>,
  )
  await expectLands('flex', ['flex', 'late', 'early'], [
    [25, 50, 'early'],
    [75, 50, 'late'],
    [125, 50, 'late'],
  ])
})

let setShown: (shown: { t: boolean; lift: boolean }) => void = () => {}

function Changing() {
  const [shown, set] = useState({ t: false, lift: false })
  setShown = set
  return (
    <View className="sp-root" ref={ref('root2')}>
      <View className="sp-a" ref={ref('a2')} />
      <View className={shown.lift ? 'sp-s sp-lift' : 'sp-s'} ref={ref('s2')} />
      {shown.t ? <View className="sp-t" ref={ref('t2')} /> : null}
    </View>
  )
}

it('keeps the order when React adds a view or a class changes', async () => {
  await render(<Changing />)
  await expectLands('root2', ['root2', 'a2', 's2'], [[50, 50, 'a2']])
  // Appended by NitroUI on top of its siblings; static, it belongs under the absolute view.
  setShown({ t: true, lift: false })
  await waitFor(() => expect(refs.t2).toBeDefined())
  await expectLands('root2', ['root2', 'a2', 's2', 't2'], [[50, 50, 'a2']])
  // `.sp-lift` makes `.sp-s` positioned with z-index 1: above the absolute view.
  setShown({ t: true, lift: true })
  await expectLands('root2', ['root2', 'a2', 's2', 't2'], [[50, 50, 's2']])
})

const read = (name: string): NativeView => JSON.parse(probe.read(refs[name] as never)) as NativeView

it('draws nothing of a hidden box, and its visible child', async () => {
  await render(
    <View className="sp-root sp-paper" ref={ref('vroot')}>
      <View className="sp-hid" ref={ref('hid')}>
        <View className="sp-vis" ref={ref('vis')} />
      </View>
      <Text className="sp-hid-text" ref={ref('hidText')}>
        hidden
      </Text>
    </View>,
  )
  await waitFor(() => expect(refs.hidText).toBeDefined())
  // Android draws the views into a bitmap (the probe's `sample`); iOS has none (-1) and is read as values.
  const paper = 0xffffffff
  if (probe.sample(refs.vroot as never, 150, 50) !== -1) {
    await waitFor(() => expect(probe.sample(refs.vroot as never, 150, 50)).toBe(paper))
    expect(probe.sample(refs.vroot as never, 2, 2)).toBe(paper)
    expect(probe.sample(refs.vroot as never, 25, 25)).toBe(0xff008000)
  } else {
    await waitFor(() => expect(fromNative(read('hid'), false)['background-color']).toBeUndefined())
    expect(fromNative(read('hid'), false)['border-top-width']).toBeUndefined()
    expect(fromNative(read('vis'), false)['background-color']).toBeDefined()
  }
  // A hidden text: transparent.
  expect(read('hidText').alpha).toBe(0)
})

it('presses the view a press lands on, not one under it (:active)', async () => {
  await render(
    <View className="sp-root" ref={ref('proot')}>
      <View className="sp-press" ref={ref('covered')} />
      <View className="sp-press" ref={ref('open')} />
      <View className="sp-cover" />
    </View>,
  )
  await waitFor(() => expect(refs.open).toBeDefined())
  const width = (name: string) => Math.round(read(name).bounds[2]!)
  // iOS: UIKit's own hit-testing gives the press to the cover; the probe can't make a touch there.
  if (!probe.press(refs.proot as never, 50, 50, true)) return
  await new Promise((r) => setTimeout(r, 50))
  expect(width('covered')).toBe(100)
  probe.press(refs.proot as never, 50, 50, false)
  probe.press(refs.proot as never, 50, 150, true)
  await waitFor(() => expect(width('open')).toBe(120))
  probe.press(refs.proot as never, 50, 150, false)
  await waitFor(() => expect(width('open')).toBe(100))
})

const tapped = new Set<string>()
function tap(name: string) {
  const t = new TapGestureRecognizer()
  t.onTap = () => {
    tapped.add(name)
  }
  return t
}
const taps = { root: tap('root'), under: tap('under'), over: tap('over'), auto: tap('auto'), inherit: tap('inherit') }

/**
 * Where a press at each point lands: iOS the deepest view UIKit's hit test gives (the probe's `hit`); Android the tap
 * recognizers that fired on a real press (every recognizer on the stream's path sees it, as on the web an event
 * bubbles through ancestors; the probe's `hit` would count a view that lets presses through as a target).
 */
async function landings(points: [number, number][], names: string[]): Promise<string[]> {
  const out: string[] = []
  for (const [x, y] of points) {
    if (probe.press(refs.peRoot as never, x, y, true)) {
      tapped.clear()
      probe.press(refs.peRoot as never, x, y, false)
      await waitFor(() => expect(tapped.size).toBeGreaterThan(0))
      out.push([...tapped].sort().join(' '))
    } else {
      const n = lands('peRoot', x, y, names)
      out.push(n === 'peRoot' ? 'root' : (n ?? 'none'))
    }
  }
  return out
}

for (const over of ['sp-over', 'sp-over-hidden']) {
  it(`lets a press through a ${over === 'sp-over' ? 'pointer-events: none' : 'visibility: hidden'} box, and not through its auto child`, async () => {
    await render(
      <View className="sp-root" ref={ref('peRoot')} gestureRecognizers={[taps.root]}>
        <View className="sp-under" ref={ref('under')} gestureRecognizers={[taps.under]} />
        <View className={over} ref={ref('over')} gestureRecognizers={[taps.over]}>
          <View className="sp-auto" ref={ref('auto')} gestureRecognizers={[taps.auto]} />
          <View className="sp-inherit" ref={ref('inherit')} gestureRecognizers={[taps.inherit]} />
        </View>
      </View>,
    )
    await waitFor(() => expect(refs.inherit).toBeDefined())
    const android = probe.press(refs.peRoot as never, -1000, -1000, false)
    const want = (a: string, i: string) => (android ? a : i)
    const names = ['peRoot', 'under', 'over', 'auto', 'inherit']
    await waitFor(async () =>
      expect(await landings([[25, 25], [25, 75], [150, 150], [250, 250]], names)).toEqual([
        // The auto child takes it; its parent's recognizer sees its stream on Android.
        want('auto over root', 'auto'),
        // The inheriting child and the box's own area let it through to what is under them.
        want('root under', 'under'),
        want('root under', 'under'),
        'root',
      ]),
    )
  })
}

it("the kit's overlay host: a none host, contents wrappers, an auto overlay inside; the page under it takes the rest", async () => {
  await render(
    <View className="sp-root" ref={ref('peRoot')} gestureRecognizers={[taps.root]}>
      <View className="sp-under" ref={ref('under')} gestureRecognizers={[taps.under]} />
      <View className="sp-host" ref={ref('over')} gestureRecognizers={[taps.over]}>
        <View className="sp-contents">
          <View className="sp-dialog" ref={ref('auto')} gestureRecognizers={[taps.auto]} />
        </View>
        <View className="sp-contents" />
      </View>
    </View>,
  )
  await waitFor(() => expect(refs.auto).toBeDefined())
  const android = probe.press(refs.peRoot as never, -1000, -1000, false)
  const want = (a: string, i: string) => (android ? a : i)
  await waitFor(async () =>
    expect(await landings([[25, 25], [150, 150], [250, 250]], ['peRoot', 'under', 'over', 'auto'])).toEqual([
      want('auto over root', 'auto'),
      want('root under', 'under'),
      'root',
    ]),
  )
})

it('a truncated text is one line in a narrow box, a wrapping one several', async () => {
  await render(
    <View className="sp-narrow">
      <Text className="sp-truncate" ref={ref('truncated')}>
        A line far longer than the box it sits in
      </Text>
      <Text ref={ref('wrapped')}>A line far longer than the box it sits in</Text>
      <Text ref={ref('word')}>Word</Text>
    </View>,
  )
  await waitFor(() => expect(refs.word).toBeDefined())
  const height = (name: string) => read(name).bounds[3]!
  await waitFor(() => expect(height('wrapped')).toBeGreaterThan(height('word') * 2))
  expect(Math.round(height('truncated'))).toBe(Math.round(height('word')))
  expect(Math.round(read('truncated').bounds[2]!)).toBe(80)
})

// A transformed box takes presses where it is drawn (CSS Transforms 1 §6: hit testing follows the transform), as
// UIKit's hitTest does with the layer's transform. Each box is 100 × 100 at the root's top left; the points are CSS's
// arithmetic for the classes: one inside the drawn box, one inside the layout box only.
for (const [name, drawn, layoutOnly] of [
  ['sp-t-translate', [200, 50], [50, 50]], // translateX(150px): drawn at x 150–250
  ['sp-t-translate-prop', [200, 50], [50, 50]], // translate: 150px 0, the same
  ['sp-t-scale', [150, 150], [250, 250]], // scale 2 about the top left: drawn 0–200 (no layout-only point: a far one)
  ['sp-t-rotate', [50, 150], [50, 50]], // rotate 90deg about the bottom left: drawn at y 100–200
  ['sp-t-flip', [150, 50], [50, 50]], // scaleX(-1) about the top right: drawn at x 100–200
] as const) {
  it(`a press lands where a transformed box is drawn: ${name}`, async () => {
    await render(
      <View className="sp-root sp-paper" ref={ref('root')}>
        <View className={`sp-t-box ${name}`} ref={ref('t')} />
      </View>,
    )
    await expectLands('root', ['root', 't'], [
      [drawn[0], drawn[1], 't'],
      [layoutOnly[0], layoutOnly[1], 'root'],
    ])
  })
}

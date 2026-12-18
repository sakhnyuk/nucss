// Third-party views (docs/THIRD-PARTY-VIEWS.md): nitro-ui-glass's LiquidGlassView, a view of another package registered
// through NitroUI's registerView — on iOS 26+ a UIVisualEffectView whose children live in its contentView, on Android a
// plain NitroViewGroup. For CSS it has no element and takes no class (its setters are its own): only `*`, structural
// pseudo-classes and combinators reach it, and the web's rule applies — a box a rule matches is styled. Its own
// layout follows its `layout` prop (NitroUI's semantics), inside and around our CSS boxes.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { Text, View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import { LiquidGlassView } from 'nitro-ui-glass'
import { Appearance } from 'nitro-ui-renderer'
import { differences, fromBrowser, fromNative, nativeFrame, nativelyRead, snappedFrame, type NativeView } from '../../conformance/css/values'
import './glass-probe.css'

const probe = new CssProbe()
const refs: Record<string, unknown> = {}
const ref = (name: string) => (r: unknown) => {
  refs[name] = r
}
const read = (name: string) => JSON.parse(probe.read(refs[name] as never)) as NativeView
const hex = (argb: number) => '#' + (argb >>> 0).toString(16).padStart(8, '0').slice(2)

it('a glass view in a CSS flex row: its size from its layout prop, our boxes laid out around it', async () => {
  await render(
    <View className="gl-row" ref={ref('row')}>
      <View className="gl-side" ref={ref('s1')} />
      <LiquidGlassView ref={ref('glass')} layout={{ width: 100, height: 60 }} style={{ cornerRadius: 16 }} />
      <View className="gl-side" ref={ref('s2')} />
    </View>,
  )
  await waitFor(() => expect(refs.s2).toBeDefined())
  const scale = read('row').pixelScale!
  await waitFor(() => expect(nativeFrame(read('glass'))).toEqual(snappedFrame([58, 8, 100, 60], scale)))
  expect(nativeFrame(read('s1'))).toEqual(snappedFrame([8, 8, 40, 30], scale))
  expect(nativeFrame(read('s2'))).toEqual(snappedFrame([168, 8, 40, 30], scale))
  // Nothing of CSS painted on it: no rule reaches it.
  expect(fromNative(read('glass'), false)['background-color']).toBeUndefined()
})

it('our View and Text inside a glass view: laid out by its layout prop, painted as anywhere', async () => {
  await render(
    <View className="gl-row">
      <LiquidGlassView ref={ref('glass2')} layout={{ padding: 12 }}>
        <View className="gl-in" ref={ref('in')} />
        <Text className="gl-text" ref={ref('text')}>Glass</Text>
      </LiquidGlassView>
    </View>,
  )
  await waitFor(() => expect(refs.text).toBeDefined())
  const scale = read('glass2').pixelScale!
  // Frames are in the superview: the glass's content view on iOS, which covers it from (0, 0).
  await waitFor(() => expect(nativeFrame(read('in'))).toEqual(snappedFrame([12, 12, 50, 20], scale)))
  expect(nativeFrame(read('text'))[0]).toBeCloseTo(12, 0)
  expect(nativeFrame(read('text'))[1]).toBeCloseTo(32, 0)
  const box = { 'background-color': 'rgb(0, 128, 0)' }
  expect(differences(nativelyRead(fromBrowser({ style: box, width: 50, height: 20, text: false })), fromNative(read('in'), false))).toEqual([])
  const text = { color: 'rgb(0, 0, 255)', 'font-size': '15px', 'font-weight': '400' }
  expect(differences(nativelyRead(fromBrowser({ style: text, width: 0, height: 0, text: true })), fromNative(read('text'), true))).toEqual([])
})

it('a rule that reaches a glass view styles its box (the web rule), and its children stay above it', async () => {
  await render(
    <View className="gl-parent" ref={ref('parent')}>
      <LiquidGlassView ref={ref('glass3')} layout={{ height: 60, padding: 10 }}>
        <View className="gl-in" ref={ref('in3')} />
      </LiquidGlassView>
    </View>,
  )
  await waitFor(() => expect(refs.in3).toBeDefined())
  const painted = { opacity: '0.5', 'background-color': 'rgb(0, 0, 255)', 'border-top-width': '4px', 'border-right-width': '4px', 'border-bottom-width': '4px', 'border-left-width': '4px', 'border-top-style': 'solid', 'border-right-style': 'solid', 'border-bottom-style': 'solid', 'border-left-style': 'solid', 'border-top-color': 'rgb(255, 0, 0)', 'border-right-color': 'rgb(255, 0, 0)', 'border-bottom-color': 'rgb(255, 0, 0)', 'border-left-color': 'rgb(255, 0, 0)' }
  // iOS, a known difference: the glass view's layer keeps opacity 1 after the rule's 0.5 (the painter sets the view's
  // alpha, as on any view; UIKit's visual effect view doesn't keep it — cause not established, docs/THIRD-PARTY-VIEWS.md).
  // Android applies it, as the web does. The test says so, so a change on either side shows.
  const ios = read('glass3').android === undefined
  const { opacity: _, ...paintedIOS } = painted
  await waitFor(() => expect(differences(nativelyRead(fromBrowser({ style: ios ? paintedIOS : painted, width: 200, height: 60, text: false })), fromNative(read('glass3'), false))).toEqual([]))
  if (ios) expect(read('glass3').layer.opacity).toBe(1)
  // Its child is inside the border the rule gave it and the padding of its layout prop (4 + 10), as on the web, and
  // drawn over the glass's own painting.
  expect(nativeFrame(read('in3'))).toEqual(snappedFrame([14, 14, 50, 20], read('glass3').pixelScale!))
  // Android draws it into a bitmap (iOS: -1): the child's green, not the glass's blue (the whole box is at opacity 0.5).
  const pixel = probe.sample(refs.glass3 as never, 34, 24)
  if (pixel !== -1) expect(((pixel >>> 8) & 0xff) > (pixel & 0xff)).toBe(true)
})

it('a press reaches our view inside a glass view (:active), and the theme switch repaints it', async () => {
  await render(
    <View className="gl-row" ref={ref('proot')}>
      <LiquidGlassView ref={ref('glass4')} layout={{ padding: 10 }}>
        <View className="gl-press" ref={ref('press')} />
        <View className="gl-scheme" ref={ref('scheme')} />
      </LiquidGlassView>
    </View>,
  )
  await waitFor(() => expect(refs.scheme).toBeDefined())
  // UIKit's and Android's own hit-testing: a press at the child's place lands on it, through the glass.
  expect(probe.hit(refs.proot as never, 8 + 10 + 20, 8 + 10 + 20, [refs.glass4 as never, refs.press as never])).toBe(1)
  // iOS: the probe can't make a touch (UIKit has no public way); Android: through the window's touch path.
  if (probe.press(refs.proot as never, 38, 38, true)) {
    await waitFor(() => expect(Math.round(read('press').bounds[2]!)).toBe(120))
    probe.press(refs.proot as never, 38, 38, false)
    await waitFor(() => expect(Math.round(read('press').bounds[2]!)).toBe(100))
  }
  // The theme: pixels where the platform gives them (Android; iOS resolves dynamic colors itself, as in scheme.harness).
  if (probe.sample(refs.scheme as never, 5, 5) === -1) return
  for (const scheme of ['dark', 'light'] as const) {
    Appearance.setColorScheme(scheme)
    await waitFor(() => expect(hex(probe.sample(refs.scheme as never, 5, 5))).toBe(scheme === 'dark' ? '#000000' : '#ffffff'), { timeout: 3000 })
  }
  Appearance.setColorScheme('auto')
})

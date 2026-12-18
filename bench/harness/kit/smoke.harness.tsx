// The showcase app's smoke test: Tailwind classes in this file reach the engine through the app's own stylesheet
// (src/app.css), and the platform's views hold what Chrome computes for them (read back by @nucss/bench's
// probe, compared in conformance/css/values.ts's form). Chrome's values written out below (Tailwind 4.3.5).
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { Text, View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import { differences, fromBrowser, fromNative, nativeFrame, nativelyRead, snappedFrame, type NativeView } from '../../../conformance/css/values'
import '../../src/kit.css'
import '../../src/kit-icons.css'

const probe = new CssProbe()
// rounded-xl is the kit theme's `calc(var(--radius) + 4px)` (src/theme.css, shadcn's scale): 0.625rem + 4px.
const radius = Object.fromEntries(['top-left', 'top-right', 'bottom-right', 'bottom-left'].map((c) => [`border-${c}-radius`, '14px']))

it('paints a Tailwind box and text as Chrome computes them', async () => {
  let root: unknown
  await render(
    <View className="items-start p-2" ref={(r: unknown) => { root = r }}>
      <View className="w-40 rounded-xl bg-red-500 p-4">
        <Text className="text-lg font-semibold text-white">Smoke</Text>
      </View>
    </View>,
  )
  await waitFor(() => expect(root).toBeDefined())
  const read = JSON.parse(probe.read(root as never)) as NativeView
  const box = read.children![0]!
  // p-2 = 8; w-40 = 160; text-lg's line height 28 + p-4 twice.
  const round2 = (rect: readonly number[]) => rect.map((n) => Math.round(n * 100) / 100)
  expect(round2(nativeFrame(box))).toEqual(round2(snappedFrame([8, 8, 160, 60], read.pixelScale!)))
  const expected = fromBrowser({ style: { 'background-color': 'oklch(0.637 0.237 25.331)', ...radius }, width: 160, height: 60, text: false })
  expect(differences(nativelyRead(expected), fromNative(box, false))).toEqual([])
  const text = box.children![0]!
  const textExpected = fromBrowser({ style: { color: 'rgb(255, 255, 255)', 'font-size': '18px', 'font-weight': '600' }, width: 0, height: 0, text: true })
  expect(differences(nativelyRead(textExpected), fromNative(text, true))).toEqual([])
})

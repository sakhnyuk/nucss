// nuc-bench layer 2: the probe reads back from UIKit what nucss's painter set (packages/bench),
// compared in conformance/css/values.ts's form with what Chrome's getComputedStyle gives for the same CSS
// (bench/harness/bench-probe.css; Chrome's strings written out below).
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { Text, View } from '@nucss/core'
import { CssProbe } from '@nucss/bench'
import { differences, fromBrowser, fromNative, nativeFrame, nativelyRead, snappedFrame, type NativeView } from '../../conformance/css/values'
import './bench-probe.css'

const probe = new CssProbe()

const box = {
  'background-color': 'rgb(51, 102, 204)',
  opacity: '0.5',
  ...Object.fromEntries(['top', 'right', 'bottom', 'left'].flatMap((s) => [[`border-${s}-width`, '2px'], [`border-${s}-style`, 'solid'], [`border-${s}-color`, 'rgb(255, 0, 0)']])),
  ...Object.fromEntries(['top-left', 'top-right', 'bottom-right', 'bottom-left'].map((c) => [`border-${c}-radius`, '8px'])),
  'box-shadow': 'rgba(0, 0, 0, 0.5) 0px 2px 4px 0px',
  transform: 'matrix(0.984808, 0.173648, -0.173648, 0.984808, 0, 0)',
  'transform-origin': '52px 32px',
}
const text = { color: 'rgb(0, 255, 0)', 'font-size': '20px', 'font-weight': '700' }

it('reads a painted box and a text as Chrome computes them', async () => {
  let root: unknown
  await render(
    <View className="nbp-root" ref={(r: unknown) => { root = r }}>
      <View className="nbp-box" />
      <Text className="nbp-text">Probe</Text>
    </View>,
  )
  await waitFor(() => expect(root).toBeDefined())
  const read = JSON.parse(probe.read(root as never)) as NativeView
  const [boxView, textView] = read.children as [NativeView, NativeView]
  // Layout as given (10 px padding; the box is 100 x 60 plus its 2 px border, border-box sizing off), on the device's
  // pixel grid: a fractional density (2.8125 px per dp) puts the box on whole pixels, as the engine snaps it.
  expect(read.pixelScale).toBeGreaterThan(0)
  expect(nativeFrame(boxView)).toEqual(snappedFrame([10, 10, 104, 64], read.pixelScale!))
  const boxDiff = differences(nativelyRead(fromBrowser({ style: box, width: 104, height: 64, text: false })), fromNative(boxView, false))
  expect(boxDiff).toEqual([])
  const textDiff = differences(nativelyRead(fromBrowser({ style: text, width: 0, height: 0, text: true })), fromNative(textView, true))
  expect(textDiff).toEqual([])
})

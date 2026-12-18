// The document root (docs/JS-VALUES.md): `documentElement`'s classes and attributes reach
// every tree's rules, repaint, and render useCSSVariable again, in the real app.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { documentElement, useCSSVariable, View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import { fromNative, nativeFrame, snappedFrame, type NativeView } from '../../conformance/css/values'
import './document-probe.css'

const probe = new CssProbe()
const seen: { w?: unknown } = {}

function Probe() {
  seen.w = useCSSVariable('--dp-w')
  return null
}

it('classes and attributes on the document root restyle every tree and its values', async () => {
  let root: unknown
  await render(
    <View ref={(r: unknown) => { root = r }}>
      <View className="dp-card" />
      <View className="dp-tint" />
      <Probe />
    </View>,
  )
  await waitFor(() => expect(root).toBeDefined())
  const read = () => (JSON.parse(probe.read(root as never)) as NativeView).children as NativeView[]
  // The card's size at the root's top left, on the device's pixel grid: a fractional density (2.25 px per dp on a
  // Galaxy A23) puts it on whole pixels, as the engine snaps it.
  const scale = (JSON.parse(probe.read(root as never)) as NativeView).pixelScale!
  const size = (w: number, h: number) => snappedFrame([0, 0, w, h], scale).slice(2)
  try {
    expect(nativeFrame(read()[0]!).slice(2)).toEqual(size(10, 10))
    expect(seen.w).toBe(10)
    documentElement.classList.add('dp-blue', 'dp-dark')
    documentElement.setAttribute('data-dp', 'big')
    expect(documentElement.className).toBe('dp-blue dp-dark')
    await waitFor(() => expect(nativeFrame(read()[0]!).slice(2)).toEqual(size(70, 50)))
    await waitFor(() => expect(seen.w).toBe(70))
    const tint = fromNative(read()[1]!, false)['background-color']
    expect(tint).toEqual({ kind: 'color', linear: [0, 0, 1], alpha: 1, space: 'srgb' })
    documentElement.removeAttribute('data-dp')
    expect(documentElement.classList.toggle('dp-blue')).toBe(false)
    await waitFor(() => expect(nativeFrame(read()[0]!).slice(2)).toEqual(size(10, 30)))
    await waitFor(() => expect(seen.w).toBe(10))
  } finally {
    documentElement.className = ''
    documentElement.removeAttribute('data-dp')
  }
})

// NitroUI's props on nucss's components (docs/COMPONENTS.md), in the real app: the ones a component passes to
// NitroUI's native view, read back beside the CSS that styles the same view; and NitroUI's own components inside
// nucss's views.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { Image, Text, TextInput, View } from '@nucss/core'
import { CssProbe } from '@nucss/bench'
import { Platform } from 'nitro-ui-core'
import { MaskedView, Text as NitroText, View as NitroView } from 'nitro-ui-renderer'
import type { ImageView, Label, View as NativeView } from 'nitro-ui-renderer/hybrids'
import landscape from '../src/assets/images/landscape.jpg'
import './components-probe.css'

const probe = new CssProbe()
const ios = Platform.OS === 'ios'
const WHITE = 0xffffff
const rgb = (argb: number) => (argb < 0 ? -1 : argb & 0xffffff)
/** Whether two colors are the same picture's: every channel within a few steps (two decodes of one JPEG). */
const near = (a: number, b: number) =>
  a >= 0 && b >= 0 && [16, 8, 0].every((shift) => Math.abs(((a >> shift) & 255) - ((b >> shift) & 255)) <= 6)

/** An image of 160 x 100 in a white wrapper, with the classes and the prop; the colors it shows at the points. */
async function picture(className: string, hardware: boolean | undefined, points: [number, number][]) {
  let wrap: unknown
  let image: ImageView | null = null
  await render(
    <View className="cp-wrap" ref={(r: unknown) => { wrap = r }}>
      <Image className={`cp-img ${className}`} image={landscape} androidEnableHardwareBitmap={hardware} ref={(r) => { image = r }} />
    </View>,
  )
  const read = () => points.map(([x, y]) => rgb(probe.sample(wrap as never, x, y)))
  // The picture loads after the view has its size: until then the wrapper shows through.
  await waitFor(() => expect(read()[0]).not.toBe(WHITE), { timeout: 5000 })
  await new Promise<void>((resolve) => setTimeout(resolve, 150))
  return { colors: read(), image: image as ImageView | null }
}

const IMAGE_CASES: { name: string; className: string; points: [number, number][] }[] = [
  { name: 'object-fit: cover (the default)', className: '', points: [[80, 50], [10, 10], [150, 90]] },
  { name: 'object-fit: contain', className: 'cp-fit', points: [[80, 50], [40, 50], [120, 50]] },
  { name: 'a border radius', className: 'cp-round', points: [[80, 50], [30, 30]] },
  { name: 'a mask', className: 'cp-mask', points: [[80, 25], [40, 40]] },
  { name: 'a drop shadow', className: 'cp-shadow', points: [[80, 50], [20, 20]] },
  { name: 'an opacity transition', className: 'cp-fade', points: [[80, 50], [20, 20]] },
]

for (const c of IMAGE_CASES) {
  it(`androidEnableHardwareBitmap: an Image with ${c.name} draws the same picture with it`, async () => {
    const plain = await picture(c.className, undefined, c.points)
    const hardware = await picture(c.className, true, c.points)
    // The prop reaches NitroUI's image view on both platforms (iOS keeps it and ignores it).
    expect(hardware.image!.androidEnableHardwareBitmap).toBe(true)
    expect(plain.image!.androidEnableHardwareBitmap ?? false).toBe(false)
    const same = hardware.colors.map((color, i) => near(color, plain.colors[i]!))
    expect(same).toEqual(c.points.map(() => true))
  })
}

it('an Image cut by a mask shows the wrapper outside the mask, with androidEnableHardwareBitmap too', async () => {
  // The mask is the picture's top 50 px: below it the white wrapper.
  for (const hardware of [undefined, true]) {
    const p = await picture('cp-mask', hardware, [[80, 25], [80, 75]])
    expect(p.colors[1]).toBe(WHITE)
  }
})

it("a ref to an Image is NitroUI's image view", async () => {
  const p = await picture('', undefined, [[80, 50]])
  expect(typeof p.image!.setTintColor).toBe('function')
  expect(Math.round(p.image!.getFrame().width)).toBe(160)
})

it('a ref to a Text is its native view, a label when the text has no nested texts', async () => {
  let plain: NativeView | null = null
  let rich: NativeView | null = null
  await render(
    <View className="cp-wrap">
      <Text className="cp-text" ref={(r) => { plain = r }}>One line</Text>
      <Text className="cp-text" ref={(r) => { rich = r }}>One <Text>line</Text></Text>
    </View>,
  )
  await waitFor(() => expect(plain !== null && rich !== null).toBe(true))
  await waitFor(() => expect(plain!.getFrame().height).toBeGreaterThan(0))
  expect(rich!.getFrame().height).toBe(plain!.getFrame().height)
  // A label's own members, by a cast: its text, and its line count (zero on iOS in a Release build).
  expect((plain as unknown as Label).text).toBe('One line')
  expect(typeof (plain as unknown as Label).lineCount).toBe('number')
  expect(typeof (rich as unknown as Label).lineCount).toBe('number')
})

it("NitroUI's own Text with iosRenderer=\"core-text\" inside nucss's views is styled by its props, not by CSS", async () => {
  let inCss: Label | null = null
  let alone: Label | null = null
  let wrap: unknown
  const text = (ref: (r: Label | null) => void) => (
    <NitroText iosRenderer="core-text" numberOfLines={1} fontSize={20} color="#ff0000" ref={ref}>Core Text</NitroText>
  )
  await render(
    <NitroView>
      {/* Inherited text styles, and a universal rule's box styles are not in this sheet. */}
      <View className="cp-wrap cp-loud" ref={(r: unknown) => { wrap = r }}>{text((r) => { inCss = r })}</View>
      <NitroView layout={{ width: 200 }}>{text((r) => { alone = r })}</NitroView>
    </NitroView>,
  )
  await waitFor(() => expect(inCss !== null && alone !== null).toBe(true))
  await waitFor(() => expect(alone!.getFrame().height).toBeGreaterThan(0))
  expect(inCss!.iosRenderer).toBe(ios ? 'core-text' : inCss!.iosRenderer)
  // The same line as outside any CSS: 20 pt, not the wrapper's 40 px with letter spacing.
  expect(Math.round(inCss!.getFrame().height)).toBe(Math.round(alone!.getFrame().height))
  expect(inCss!.getFrame().height).toBeLessThan(34)
  // Drawn in its own color: red glyphs somewhere on its line, and no blue.
  const frame = inCss!.getFrame()
  let red = 0
  let blue = 0
  for (let x = 1; x < Math.min(frame.width, 120); x += 1) {
    for (let y = 2; y < frame.height - 1; y += 2) {
      const c = rgb(probe.sample(wrap as never, x, y))
      if (((c >> 16) & 255) > 200 && (c & 255) < 80 && ((c >> 8) & 255) < 80) red++
      if ((c & 255) > 200 && ((c >> 16) & 255) < 80) blue++
    }
  }
  expect(red).toBeGreaterThan(0)
  expect(blue).toBe(0)
})

it("a TextInput's style prop is its inline style: it beats the class, as on a View", async () => {
  let wrap: unknown
  const tree = (background: string | undefined) => (
    <View className="cp-wrap" ref={(r: unknown) => { wrap = r }}>
      <View className="cp-box" style={{ background: '#0000ff' }} />
      <TextInput className="cp-field" style={background === undefined ? undefined : { background }} />
      <TextInput className="cp-field" />
    </View>
  )
  const result = await render(tree('#0000ff'))
  const read = () => [10, 50, 90].map((y) => rgb(probe.sample(wrap as never, 60, y)))
  await waitFor(() => expect(read()[0]).toBe(0x0000ff))
  await new Promise<void>((resolve) => setTimeout(resolve, 150))
  expect(read()).toEqual([0x0000ff, 0x0000ff, 0xff0000])
  // Another value, then none: the class's color is back.
  await result.rerender(tree('#00ff00'))
  await waitFor(() => expect(read()).toEqual([0x0000ff, 0x00ff00, 0xff0000]))
  await result.rerender(tree(undefined))
  await waitFor(() => expect(read()).toEqual([0x0000ff, 0xff0000, 0xff0000]))
})

it("a TextInput's layout prop is its inline style: it beats the class", async () => {
  let field: NativeView | null = null
  await render(
    <View className="cp-wrap">
      <TextInput className="cp-field" layout={{ height: 60 }} ref={(r) => { field = r }} />
    </View>,
  )
  await waitFor(() => expect(field).not.toBe(null))
  await waitFor(() => expect(Math.round(field!.getFrame().height)).toBe(60))
  expect(Math.round(field!.getFrame().width)).toBe(120)
})

it("NitroUI's MaskedView shows nucss's views through a mask that is one of nucss's views", async () => {
  let wrap: unknown
  await render(
    <View className="cp-wrap" ref={(r: unknown) => { wrap = r }}>
      <MaskedView layout={{ width: 100, height: 40 }} maskElement={<View className="cp-half" />}>
        <View className="cp-fill" />
      </MaskedView>
    </View>,
  )
  // The mask is the left half: the content shows there, the wrapper beside it.
  await waitFor(() => expect([25, 75].map((x) => rgb(probe.sample(wrap as never, x, 20)))).toEqual([0xff0000, WHITE]))
})

it("a universal rule styles NitroUI's own View; a type selector names nucss's components only", async () => {
  let wrap: unknown
  await render(
    <View className="cp-wrap cp-scope" ref={(r: unknown) => { wrap = r }}>
      <NitroView />
      <View />
    </View>,
  )
  const read = () => [10, 30].map((y) => rgb(probe.sample(wrap as never, 30, y)))
  await waitFor(() => expect(read()).toEqual([0xff0000, 0x0000ff]))
})

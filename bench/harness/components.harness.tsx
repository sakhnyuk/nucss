// NitroUI's props on nucss's components (docs/COMPONENTS.md), in the real app: the ones a component passes to
// NitroUI's native view, read back beside the CSS that styles the same view; and NitroUI's own components inside
// nucss's views.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { Image, Text, TextInput, View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import { Platform } from 'nitro-ui-core'
import { MaskedView, Text as NitroText, View as NitroView, type TextInputRef } from 'nitro-ui-renderer'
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

if (ios) {
  it('an Image paints an SF Symbol and clears it when the source is removed', async () => {
    let wrap: unknown
    const draw = (filled: boolean) => render(
      <View className="cp-wrap" ref={(r: unknown) => { wrap = r }}>
        <Image className="cp-img cp-fit" image={filled ? { sfSymbol: 'circle.fill' } : undefined} style={{ tintColor: '#ff0000' }} />
      </View>,
    )
    const center = () => rgb(probe.sample(wrap as never, 80, 50))
    await draw(true)
    await waitFor(() => expect(center()).toBe(0xff0000))
    await draw(false)
    await waitFor(() => expect(center()).toBe(WHITE))
  })
}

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

/** NitroUI's own `Text` (20 pt, red) in a nucss view whose CSS sets text styles (blue, 40 px, spaced), and alone. */
async function nitroText(renderer: 'label' | 'core-text') {
  let inCss: Label | null = null
  let alone: Label | null = null
  let wrap: unknown
  const text = (ref: (r: Label | null) => void) =>
    renderer === 'core-text' ? (
      <NitroText iosRenderer="core-text" numberOfLines={1} fontSize={20} color="#ff0000" ref={ref}>Core Text</NitroText>
    ) : (
      <NitroText numberOfLines={1} fontSize={20} color="#ff0000" ref={ref}>Core Text</NitroText>
    )
  await render(
    <NitroView>
      <View className="cp-wrap cp-loud" ref={(r: unknown) => { wrap = r }}>{text((r) => { inCss = r })}</View>
      <NitroView layout={{ width: 200 }}>{text((r) => { alone = r })}</NitroView>
    </NitroView>,
  )
  await waitFor(() => expect(inCss !== null && alone !== null).toBe(true))
  await waitFor(() => expect(alone!.getFrame().height).toBeGreaterThan(0))
  await new Promise<void>((resolve) => setTimeout(resolve, 100))
  const frame = inCss!.getFrame()
  // The glyphs' colors on its line: red is its `color` prop, blue the wrapper's CSS `color`.
  let red = 0
  let blue = 0
  for (let x = 1; x < Math.min(frame.width, 160); x += 1) {
    for (let y = 2; y < frame.height - 1; y += 2) {
      const c = rgb(probe.sample(wrap as never, x, y))
      if (((c >> 16) & 255) > 200 && (c & 255) < 80 && ((c >> 8) & 255) < 80) red++
      if ((c & 255) > 200 && ((c >> 16) & 255) < 80) blue++
    }
  }
  return { label: inCss as unknown as Label, height: Math.round(frame.height), aloneHeight: Math.round(alone!.getFrame().height), red, blue }
}

it("NitroUI's own Text inside nucss's views takes the text styles its ancestors' CSS declares, over its props", async () => {
  // Every box inherits, and the painter styles any label: the wrapper's 40 px and blue, not the props' 20 pt and red.
  const t = await nitroText('label')
  expect(t.height).toBeGreaterThan(t.aloneHeight + 10)
  expect([t.red, t.blue > 0]).toEqual([0, true])
})

it('iOS: with iosRenderer="core-text" it is drawn from its props, and CSS text styles do not reach it', async () => {
  const t = await nitroText('core-text')
  if (ios) {
    expect(t.label.iosRenderer).toBe('core-text')
    // The same line as outside any CSS, in its own color.
    expect(t.height).toBe(t.aloneHeight)
    expect([t.red > 0, t.blue]).toEqual([true, 0])
  } else {
    // Android has one renderer: the prop changes nothing.
    const plain = await nitroText('label')
    expect([t.height, t.blue > 0]).toEqual([plain.height, plain.blue > 0])
  }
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

it('a native text edit resizes an intrinsic TextInput without a React update', async () => {
  let field: TextInputRef | null = null
  await render(
    <View className="cp-input-row">
      <TextInput defaultValue="i" layout={{ flexShrink: 1, padding: 8 }} ref={(r) => { field = r }} />
    </View>,
  )
  await waitFor(() => expect(field!.getFrame().width).toBeGreaterThan(0))
  const initial = field!.getFrame().width
  field!.setText('a longer line of text')
  await waitFor(() => expect(field!.getFrame().width).toBeGreaterThan(initial))
  field!.setText('i')
  await waitFor(() => expect(field!.getFrame().width).toBe(initial))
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

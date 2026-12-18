// Values of the kit and of the docs' examples, read back from the platform's views by @nucss/bench's probe.
// Layout values are CSS's arithmetic for the classes written (the Chrome harness checks the engine against Chrome
// for the same features); colors are compared with what Chrome's getComputedStyle gives for Tailwind 4.3.5's palette.
import { describe, expect, it, render, waitFor } from 'nitro-ui-harness'
import { Text, View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import type { ReactNode } from 'react'
import { differences, fromBrowser, fromNative, nativeFrame, nativelyRead, snappedFrame, type NativeView } from '../../../conformance/css/values'
import '../../src/kit.css'
import '../../src/kit-icons.css'
import { Areas } from '../../../showcase/src/docs/grid/Areas'
import { Cols } from '../../../showcase/src/docs/grid/Cols'
import { ContainerBox } from '../../../showcase/src/docs/media/Container'
import { Fixed } from '../../../showcase/src/docs/stacking/Fixed'
import { Accordion, AccordionContent, AccordionItem, AccordionTrigger } from '../../../showcase/src/kit/accordion'
import { Alert, AlertDescription, AlertTitle } from '../../../showcase/src/kit/alert'
import { Button } from '../../../showcase/src/kit/button'
import { Icon } from '../../../showcase/src/kit/icon'

const probe = new CssProbe()

async function mount(node: ReactNode, className = 'w-[300px]'): Promise<NativeView> {
  let root: unknown
  await render(<View className={className} ref={(r: unknown) => { root = r }}>{node}</View>)
  await waitFor(() => expect(root).toBeDefined())
  return JSON.parse(probe.read(root as never)) as NativeView
}
const frame = (v: NativeView) => nativeFrame(v).map((n) => Math.round(n * 100) / 100)
const snap = (
  rect: readonly number[],
  scale: number,
  opts?: { parentAbs?: readonly [number, number]; text?: boolean },
) => snappedFrame(rect, scale, opts).map((n) => Math.round(n * 100) / 100)

describe('docs examples', () => {
  it('grid-cols-3 gap-3: three equal columns of (300 - 24) / 3', async () => {
    const root = await mount(<Cols />)
    const scale = root.pixelScale!
    const grid = root.children![0]!
    expect(grid.children!.map(frame)).toEqual(
      [
        [0, 0, 92, 56], [104, 0, 92, 56], [208, 0, 92, 56],
        [0, 68, 92, 56], [104, 68, 92, 56],
      ].map((r) => snap(r, scale)),
    )
  })

  it('grid-template-areas: head, side and main, foot', async () => {
    const root = await mount(<Areas />)
    const scale = root.pixelScale!
    const layout = root.children![0]!
    expect(layout.children!.map(frame)).toEqual(
      [[0, 0, 300, 32], [0, 40, 80, 96], [88, 40, 212, 96], [0, 144, 300, 32]].map((r) => snap(r, scale)),
    )
  })

  it('position: fixed in a translated box: placed against that box (12 pt from its bottom right corner)', async () => {
    const root = await mount(<Fixed />)
    const scale = root.pixelScale!
    const box = root.children![0]!
    expect(frame(box)).toEqual(snap([0, 0, 300, 128], scale))
    expect(frame(box.children![0]!)).toEqual(snap([300 - 12 - 48, 128 - 12 - 48, 48, 48], scale))
  })

  // Chrome 158 with Tailwind 4.3.5 and border-box, the same markup: at 224 / 288 / 320 the content box is
  // 206 / 270 / 302; flex-direction column / row / row; the bar sky-500 / sky-500 / emerald-500 (oklch below).
  it('container queries: @3xs: and @2xs: read the content box (224, 288, 320 wide)', async () => {
    const pick = (v: NativeView) => Object.fromEntries(Object.entries(fromNative(v, false)).filter(([k]) => k === 'backgroundColor'))
    const bg = (color: string) =>
      Object.fromEntries(Object.entries(nativelyRead(fromBrowser({ style: { backgroundColor: color }, width: 0, height: 0, text: false }))).filter(([k]) => k === 'backgroundColor'))
    const SKY = 'oklch(0.685 0.169 237.323)'
    const EMERALD = 'oklch(0.696 0.17 162.48)'
    const cases = [['224', 206, false, SKY], ['288', 270, true, SKY], ['320', 302, true, EMERALD]] as const
    for (const [width, content, row, color] of cases) {
      const root = await mount(<ContainerBox width={width} />, 'w-[400px]')
      const scale = root.pixelScale!
      const box = root.children![0]!
      const [bar, text] = box.children![0]!.children!
      expect(frame(box)[2]).toBe(snap([0, 0, Number(width), 0], scale)[2])
      // A row puts the text beside the bar, at its top (the bar's w-16 may shrink: the text's width is the font's);
      // a column puts it under a bar as wide as the content box (inside 1px border + 8px padding = parentAbs [9, 9]).
      const [b, t] = [frame(bar!), frame(text!)]
      if (row) expect([t[0] >= b[0] + b[2], t[1]]).toEqual([true, 0])
      else expect([b[2], t[1] >= b[3]]).toEqual([snap([0, 0, content, 0], scale, { parentAbs: [9, 9] })[2], true])
      expect(differences(bg(color), pick(bar!))).toEqual([])
    }
  })
})

describe('kit', () => {
  it('Button heights: 44 default, 36 sm, 48 lg, 44 x 44 icon', async () => {
    const row = await mount(
      <View className="flex flex-row items-start gap-2">
        <Button>A</Button>
        <Button size="sm">A</Button>
        <Button size="lg">A</Button>
        <Button size="icon">+</Button>
      </View>,
    )
    const scale = row.pixelScale!
    const buttons = row.children![0]!.children!
    const heights = buttons.map((b) => frame(b)[3])
    expect(heights).toEqual([44, 36, 48, 44].map((h) => snap([0, 0, 0, h], scale)[3]))
    // The icon button's x depends on the preceding text buttons' widths, so its snapped width is within 1 device pixel
    // at fractional densities (and exact at integer densities such as 3x).
    expect(Math.abs(nativeFrame(buttons[3]!)[2] - 44)).toBeLessThanOrEqual(Number.isInteger(scale) ? 0 : 1 / scale)
  })

  it('Alert: the icon column through :has() puts the title 16 + 12 pt right of it', async () => {
    const both = await mount(
      <View className="flex flex-col gap-2">
        <Alert>
          <Icon name="circle-check" />
          <AlertTitle>Title</AlertTitle>
          <AlertDescription>Text</AlertDescription>
        </Alert>
        <Alert>
          <AlertTitle>Title</AlertTitle>
        </Alert>
      </View>,
    )
    const scale = both.pixelScale!
    const [withIcon, without] = both.children![0]!.children!
    // px-4 and a 1 pt border: the grid's content starts at 17.
    expect(frame(withIcon!.children![0]!).slice(0, 1)).toEqual([snap([17, 0, 16, 16], scale)[0]])
    expect(frame(withIcon!.children![1]!)[0]).toBe(snap([17 + 16 + 12, 0, 0, 0], scale, { text: true })[0])
    expect(frame(without!.children![0]!)[0]).toBe(snap([17, 0, 0, 0], scale, { text: true })[0])
  })

  it('theme tokens: the rose theme\'s primary, light and dark, as Chrome computes Tailwind\'s rose-600 and rose-500', async () => {
    const read = await mount(
      <View className="flex flex-col">
        <View className="theme-rose light h-4 bg-primary" />
        <View className="theme-rose dark h-4 bg-primary" />
        <View className="dark h-4 bg-background" />
      </View>,
    )
    const [light, dark, background] = read.children![0]!.children!
    const expect_ = (color: string, v: NativeView) =>
      expect(differences(nativelyRead(fromBrowser({ style: { 'background-color': color }, width: 300, height: 16, text: false })), fromNative(v, false))).toEqual([])
    expect_('oklch(0.586 0.253 17.585)', light!)
    expect_('oklch(0.645 0.246 16.439)', dark!)
    expect_('oklch(0.145 0 0)', background!)
  })

  // The icon is a box painted bg-current through its SVG as a mask: its color is the text color it inherits.
  it("Icon: its box in the inherited text color (destructive's light value, as Chrome computes it), size-6", async () => {
    const read = await mount(
      <View className="text-destructive">
        <Icon name="check" className="size-6" />
      </View>,
    )
    const icon = read.children![0]!.children![0]!
    const bg = Object.fromEntries(Object.entries(fromNative(icon, false)).filter(([k]) => k === 'backgroundColor'))
    const want = Object.fromEntries(
      Object.entries(nativelyRead(fromBrowser({ style: { 'background-color': 'oklch(0.577 0.245 27.325)' }, width: 0, height: 0, text: false }))).filter(([k]) => k === 'backgroundColor'),
    )
    expect(differences(want, bg)).toEqual([])
    expect(frame(icon).slice(2)).toEqual(snap([0, 0, 24, 24], read.pixelScale!).slice(2))
  })

  it('Accordion: a closed item\'s content is 0 tall (height 0 to auto, interpolate-size), an open one its content\'s height', async () => {
    const read = await mount(
      <Accordion type="single" defaultValue={['a']}>
        <AccordionItem value="a">
          <AccordionTrigger>Open</AccordionTrigger>
          <AccordionContent>
            <Text>Shown</Text>
          </AccordionContent>
        </AccordionItem>
        <AccordionItem value="b">
          <AccordionTrigger>Closed</AccordionTrigger>
          <AccordionContent>
            <Text>Hidden</Text>
          </AccordionContent>
        </AccordionItem>
      </Accordion>,
    )
    const [open, closed] = read.children![0]!.children!
    const openContent = open!.children![1]!
    const closedContent = closed!.children![1]!
    // The open content: its text's line plus pb-4 (16).
    expect(frame(openContent)[3]).toBe(frame(openContent.children![0]!)[3])
    expect(frame(openContent.children![0]!)[3]).toBeGreaterThan(16)
    expect(frame(closedContent)[3]).toBe(0)
  })

  it('a Text takes the button\'s text color by inheritance', async () => {
    const read = await mount(<Button variant="destructive"><Text>Delete</Text></Button>)
    const text = read.children![0]!.children![0]!
    expect(differences(nativelyRead(fromBrowser({ style: { color: 'rgb(255, 255, 255)', 'font-size': '14px', 'font-weight': '500' }, width: 0, height: 0, text: true })), fromNative(text, true))).toEqual([])
  })
})

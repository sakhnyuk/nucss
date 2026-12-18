// The kit's states as CSS draws them from attributes (`data-state`, `aria-*`) and `disabled` (docs/SELECTORS.md):
// read back from the platform's views, colors compared with Chrome's values of shadcn's neutral tokens.
import { describe, expect, it, render, waitFor } from 'nitro-ui-harness'
import { CssEngine, View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import type { ReactNode } from 'react'
import { differences, fromBrowser, fromNative, nativeFrame, nativelyRead, snappedFrame, type NativeView } from '../../../conformance/css/values'
import '../../src/kit.css'
import '../../src/kit-icons.css'
import { Button } from '../../../showcase/src/kit/button'
import { Checkbox } from '../../../showcase/src/kit/checkbox'
import { Switch } from '../../../showcase/src/kit/switch'
import { Tabs, TabsList, TabsTrigger } from '../../../showcase/src/kit/tabs'

const probe = new CssProbe()

async function mount(node: ReactNode): Promise<NativeView> {
  let root: unknown
  await render(<View className="light w-[300px]" ref={(r: unknown) => { root = r }}>{node}</View>)
  await waitFor(() => expect(root).toBeDefined())
  return JSON.parse(probe.read(root as never)) as NativeView
}

function expectBackground(v: NativeView, color: string) {
  const expected = fromBrowser({ style: { 'background-color': color }, width: 0, height: 0, text: false })
  const only = Object.fromEntries(Object.entries(nativelyRead(expected)).filter(([k]) => k === 'background-color'))
  const actual = Object.fromEntries(Object.entries(fromNative(v, false)).filter(([k]) => k === 'background-color'))
  expect(differences(only, actual)).toEqual([])
}

const PRIMARY = 'oklch(0.205 0 0)'
const PRIMARY_FOREGROUND = 'oklch(0.985 0 0)'
const PRIMARY_DARK = 'oklch(0.922 0 0)'
const PRIMARY_FOREGROUND_DARK = 'oklch(0.205 0 0)'
const INPUT = 'oklch(0.922 0 0)'
const BACKGROUND = 'oklch(1 0 0)'

describe('states from attributes', () => {
  it('Switch: data-state=checked is the primary color, unchecked the input color', async () => {
    const read = await mount(
      <View className="flex flex-col gap-2">
        <Switch checked={false} />
        <Switch checked />
      </View>,
    )
    const [off, on] = read.children![0]!.children!
    expectBackground(off!, INPUT)
    expectBackground(on!, PRIMARY)
  })

  it('Checkbox: a 44 pt touch area; checked, its box is filled with the primary color and shows the check mark', async () => {
    const read = await mount(
      <View className="flex flex-col gap-2 p-3">
        <Checkbox checked={false} />
        <Checkbox checked />
      </View>,
    )
    const scale = read.pixelScale!
    const [off, on] = read.children![0]!.children!
    // Checkbox has -m-3 inside p-3 (12 - 12 = 0), so its 44x44 touch area sits at [0, 0] and its centered 20x20 box at [12, 12].
    expect(nativeFrame(off!).slice(2)).toEqual(snappedFrame([0, 0, 44, 44], scale).slice(2))
    const [offBox, onBox] = [off!.children![0]!, on!.children![0]!]
    expect(nativeFrame(offBox).slice(2)).toEqual(snappedFrame([12, 12, 20, 20], scale).slice(2))
    // The mark is always there; unchecked it is transparent.
    expect(offBox.children![0]!.alpha).toBe(0)
    expect(onBox.children![0]!.alpha).toBe(1)
    expectBackground(onBox, PRIMARY)
  })

  // The mark is an icon painted in its text color (`bg-current`). In a page's foreground color it would vanish on the
  // filled box (near-black on near-black in light mode): checked, the box's text is the primary's foreground.
  for (const [scheme, primary, foreground] of [
    ['light', PRIMARY, PRIMARY_FOREGROUND],
    ['dark', PRIMARY_DARK, PRIMARY_FOREGROUND_DARK],
  ] as const) {
    it(`Checkbox, ${scheme}: checked, the mark is the primary's foreground on the primary`, async () => {
      const read = await mount(
        <View className={`${scheme} flex flex-col gap-2 bg-background p-3 text-foreground`}>
          <Checkbox checked />
        </View>,
      )
      const box = read.children![0]!.children![0]!.children![0]!
      expectBackground(box, primary)
      expectBackground(box.children![0]!, foreground)
    })
  }

  it('Tabs: the active trigger has the background color', async () => {
    const read = await mount(
      <Tabs defaultValue="a">
        <TabsList>
          <TabsTrigger value="a">A</TabsTrigger>
          <TabsTrigger value="b">B</TabsTrigger>
        </TabsList>
      </Tabs>,
    )
    const list = read.children![0]!.children![0]!
    const [active] = list.children!
    expectBackground(active!, BACKGROUND)
  })

  it('Button disabled: :disabled gives opacity 0.5', async () => {
    const read = await mount(
      <View className="flex flex-col gap-2">
        <Button>On</Button>
        <Button disabled>Off</Button>
      </View>,
    )
    const [on, off] = read.children![0]!.children!
    expect(on!.alpha).toBe(1)
    expect(off!.alpha).toBeCloseTo(0.5, 3)
  })
})

// `:hover` as the showcase's Docs → States → "Hover" writes it (showcase/src/docs/states/Hover.tsx, the same classes):
// the engine is given the hover state of a view, as the platform's pointer observer gives it (iOS
// `UIHoverGestureRecognizer`, Android hover events), and the views are read back.
describe(':hover', () => {
  const engine = new CssEngine()
  const HOVER = 16
  const INDIGO_500 = 'oklch(0.585 0.233 277.117)'
  const INDIGO_700 = 'oklch(0.457 0.24 277.023)'
  type Node = { layoutNodePtr: number }

  async function mountHover() {
    const refs: { root?: unknown; box?: Node; group?: Node; tailwind?: Node } = {}
    await render(
      <View className="light flex w-[300px] flex-col gap-3" ref={(r: unknown) => { refs.root = r }}>
        <View className="h-14 rounded-lg bg-indigo-500 [&:hover]:bg-indigo-700" ref={(r: unknown) => { refs.box = r as Node }} />
        <View className="group flex flex-row p-3" ref={(r: unknown) => { refs.group = r as Node }}>
          <View className="size-10 rounded-full bg-indigo-700 group-[&:hover]:bg-indigo-500" />
        </View>
        <View className="h-14 bg-indigo-500 hover:bg-indigo-700" ref={(r: unknown) => { refs.tailwind = r as Node }} />
      </View>,
    )
    await waitFor(() => expect(refs.tailwind).toBeDefined())
    const read = () => (JSON.parse(probe.read(refs.root as never)) as NativeView).children!
    const hover = (node: Node, on: boolean) => {
      engine.setStates(node.layoutNodePtr, on ? HOVER : 0)
      engine.relayout()
    }
    return { refs, read, hover }
  }

  it('[&:hover]: applies while the view has the hover state, and no longer after', async () => {
    const { refs, read, hover } = await mountHover()
    expectBackground(read()[0]!, INDIGO_500)
    hover(refs.box!, true)
    await waitFor(() => expectBackground(read()[0]!, INDIGO_700))
    hover(refs.box!, false)
    await waitFor(() => expectBackground(read()[0]!, INDIGO_500))
  })

  it('group-[&:hover]: styles a child while its group has the hover state', async () => {
    const { refs, read, hover } = await mountHover()
    expectBackground(read()[1]!.children![0]!, INDIGO_700)
    hover(refs.group!, true)
    await waitFor(() => expectBackground(read()[1]!.children![0]!, INDIGO_500))
    hover(refs.group!, false)
    await waitFor(() => expectBackground(read()[1]!.children![0]!, INDIGO_700))
  })

  it("Tailwind's own hover: does not apply (it is inside @media (hover: hover), never true here)", async () => {
    const { refs, read, hover } = await mountHover()
    hover(refs.tailwind!, true)
    // The other rule did apply by now, so the engine has restyled: this one stays as it was.
    hover(refs.box!, true)
    await waitFor(() => expectBackground(read()[0]!, INDIGO_700))
    expectBackground(read()[2]!, INDIGO_500)
  })
})


// nucss's components as the cells of NitroUI's `List` (docs/SCROLL.md): what an author uses for horizontal
// content on Android until NitroUI's `ScrollView` scrolls sideways there (NitroUI #904). A cell is a tree of its
// own (a portal root NitroUI lays out by itself): the cells get their CSS — size, paint, a class toggled inside a
// cell, a class on the document root — and the list scrolls sideways on both platforms. The list is NitroUI's own
// component: it takes NitroUI's `layout` and `style` props, no `className`.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { documentElement, Text, View } from '@nucss/core'
import { CssProbe } from '@nucss/bench'
import { createListDataSource, List, type ListRenderers, type ScrollEvent } from 'nitro-ui-renderer'
import { useState } from 'react'
import './list-probe.css'

const probe = new CssProbe()
const hex = (argb: number) => (argb < 0 ? 'outside' : '#' + (argb >>> 0).toString(16).padStart(8, '0').slice(2))

type Frame = { x: number; y: number; width: number; height: number }
type CardRef = { getFrameInWindow(): Frame } | undefined
type Rows = { card: { title: string } }

const cards: Record<string, CardRef> = {}
const toggles: Record<string, (on: boolean) => void> = {}

function Card({ id, title }: { id: string; title: string }) {
  const [on, setOn] = useState(false)
  toggles[id] = setOn
  return (
    <View className={on ? 'ls-card ls-on' : 'ls-card'} ref={(r: unknown) => { cards[id] = r as CardRef }}>
      <Text className="ls-title">{title}</Text>
    </View>
  )
}

const renderers: ListRenderers<Rows> = {
  card: ({ item }) => <Card id={item.key} title={item.data.title} />,
}

async function mount(onScroll?: (event: ScrollEvent) => void) {
  for (const k of Object.keys(cards)) delete cards[k]
  const source = createListDataSource<Rows>()
  source.replaceData(Array.from({ length: 12 }, (_, i) => ({ key: String(i), type: 'card' as const, data: { title: `Card ${i}` } })))
  let wrap: unknown
  await render(
    <View className="ls-wrap" ref={(r: unknown) => { wrap = r }}>
      <List dataSource={source} renderers={renderers} horizontal estimatedItemSize={120} layout={{ flex: 0, height: 80 }} onScroll={onScroll} />
    </View>,
  )
  await waitFor(() => expect(cards['0'] !== undefined && cards['1'] !== undefined).toBe(true), { timeout: 5000 })
  await waitFor(() => expect(cards['0']!.getFrameInWindow().width).toBeGreaterThan(0), { timeout: 5000 })
  return { wrap, color: (id: string) => hex(probe.sample(cards[id] as never, 110, 70)) }
}

it('a cell takes its size and its paint from its CSS, and the cells stand side by side', async () => {
  const list = await mount()
  const first = cards['0']!.getFrameInWindow()
  const second = cards['1']!.getFrameInWindow()
  expect([Math.round(first.width), Math.round(first.height)]).toEqual([120, 80])
  expect([Math.round(second.x - first.x), Math.round(second.y - first.y)]).toEqual([120, 0])
  expect(list.color('0')).toBe('#ff0000')
})

it('a class toggled inside a cell restyles it', async () => {
  const list = await mount()
  toggles['1']!(true)
  await waitFor(() => expect(list.color('1')).toBe('#0000ff'))
  expect(list.color('0')).toBe('#ff0000')
  toggles['1']!(false)
  await waitFor(() => expect(list.color('1')).toBe('#ff0000'))
})

it('a class on the document root reaches the cells', async () => {
  const list = await mount()
  documentElement.classList.add('ls-dark')
  try {
    await waitFor(() => expect([list.color('0'), list.color('1')]).toEqual(['#008000', '#008000']))
  } finally {
    documentElement.classList.remove('ls-dark')
  }
  await waitFor(() => expect(list.color('0')).toBe('#ff0000'))
})

it('the list scrolls sideways', async () => {
  const list = await mount()
  // Twelve cards of 120 in a list of 300: the platform's own scrolling view below the wrapper.
  await waitFor(() => {
    const state = probe.scrollState(list.wrap as never) as number[]
    expect([state.length, state[4]]).toEqual([6, 1])
  })
})

it("the list's onScroll gives the offset while nucss's views are its cells", async () => {
  const events: ScrollEvent[] = []
  const list = await mount((e) => events.push(e))
  await waitFor(() => expect((probe.scrollState(list.wrap as never) as number[])[4]).toBe(1))
  probe.scrollTo(list.wrap as never, 240, 0, false)
  await waitFor(() => expect(Math.round(events.at(-1)?.contentOffset.x ?? -1)).toBe(240))
  // The cells keep their CSS where they are now: the third card is at the list's start.
  await waitFor(() => expect(cards['2'] !== undefined).toBe(true))
  expect(hex(probe.sample(cards['2'] as never, 110, 70))).toBe('#ff0000')
})

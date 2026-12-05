// Icons in the cells of NitroUI's `List` (docs/SCROLL.md): a cell that scrolls into view, a reused one among them,
// draws the icon of its own item. An icon is a box painted `bg-current` through its SVG as a mask (the kit's Icon); the
// cells' icons differ, so a reused cell's icon view gets another mask. On Android a list lays out the cells ahead of a
// scroll before they are in the window, where the painter once didn't look, and such a cell's icon stayed blank. Read
// back as pixels of the icon views.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { View } from '@nucss/core'
import { CssProbe } from '@nucss/bench'
import { createListDataSource, List, type ListRenderers } from 'nitro-ui-renderer'
import '../../src/kit.css'
import '../../src/kit-icons.css'

const probe = new CssProbe()
// Lucide's plus, x and minus all cross the middle of their 24 × 24 box: at 40 pt, the point (20, 20).
const NAMES = ['plus', 'x', 'minus'] as const
const CELL = 60
const COUNT = 40

type Rows = { cell: { index: number } }
const icons: Record<string, unknown> = {}

const renderers: ListRenderers<Rows> = {
  cell: ({ item }) => (
    <View className="flex size-[60px] items-center justify-center bg-white text-red-500">
      <View
        className={`icon-${NAMES[item.data.index % NAMES.length]} size-10 bg-current mask-contain mask-center mask-no-repeat`}
        ref={(r: unknown) => { icons[item.key] = r }}
      />
    </View>
  ),
}

const inked = (key: string) => (probe.sample(icons[key] as never, 20, 20) >>> 24) > 200

it('a cell that scrolls into view draws its own icon, a reused cell too', async () => {
  for (const k of Object.keys(icons)) delete icons[k]
  const source = createListDataSource<Rows>()
  source.replaceData(Array.from({ length: COUNT }, (_, index) => ({ key: String(index), type: 'cell' as const, data: { index } })))
  let wrap: unknown
  await render(
    <View className="w-[300px]" ref={(r: unknown) => { wrap = r }}>
      <List dataSource={source} renderers={renderers} horizontal estimatedItemSize={CELL} layout={{ flex: 0, height: CELL }} />
    </View>,
  )
  await waitFor(() => expect(icons['0']).toBeDefined(), { timeout: 5000 })
  await waitFor(() => expect([0, 1, 2].map((i) => inked(String(i)))).toEqual([true, true, true]), { timeout: 3000 })
  // Far along, then back, animated as a finger's scroll: the list lays out the cells ahead of where it goes (Android:
  // before they are in the window), made or reused for other items.
  for (const at of [25, 12, 33]) {
    probe.scrollAnimated(wrap as never, at * CELL, 0)
    await waitFor(() => expect(Math.round(probe.scrollState(wrap as never)[0]!)).toBe(at * CELL), { timeout: 5000 })
    await new Promise((r) => setTimeout(r, 300))
    // One cell further at once: the cell that comes in was laid out ahead by the scroll (Android: out of the window),
    // so no new cell is made and the engine solves nothing more; it must be painted already.
    probe.scrollTo(wrap as never, (at + 1) * CELL, 0, false)
    const keys = [1, 2, 3, 4, 5].map((i) => String(at + i))
    await waitFor(() => expect(keys.every((k) => icons[k] !== undefined)).toBe(true), { timeout: 3000 })
    await waitFor(() => expect(keys.map((k) => [k, inked(k)])).toEqual(keys.map((k) => [k, true])), { timeout: 2000 })
  }
})

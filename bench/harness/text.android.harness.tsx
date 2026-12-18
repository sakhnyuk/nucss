// The Android painter keeps NitroUI's own text when CSS needs no spans of it (LabelText.kt): a text styled only by
// color, size and weight shows NitroUI's string as it is, not a copy made for every label; a line height or a
// text transform makes nucss's own text, and losing them gives NitroUI's text back.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { Text, View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import type { NativeView } from '../../conformance/css/values'
import './bench-probe.css'

const probe = new CssProbe()

type Read = NativeView & { text: NativeView['text'] & { string: string; spans: number } }

async function shown(className: string, text: string): Promise<Read['text']> {
  let root: unknown
  await render(
    <View ref={(r: unknown) => { root = r }}>
      <Text className={className}>{text}</Text>
    </View>,
  )
  await waitFor(() => expect(root).toBeDefined())
  const read = JSON.parse(probe.read(root as never)) as NativeView
  return (read.children![0] as Read).text
}

it('a text CSS only colors and sizes keeps NitroUI’s plain string', async () => {
  const t = await shown('nbp-plain', 'Plain words')
  expect(t.string).toBe('Plain words')
  expect(t.pointSize).toBe(18)
  expect(t.cssWeight).toBe(600)
  expect(t.spans).toBe(0)
})

it('a line height is a span of nucss’s own text', async () => {
  const t = await shown('nbp-plain nbp-tall', 'Tall words')
  expect(t.string).toBe('Tall words')
  expect(t.spans).toBeGreaterThan(0)
})

it('a text transform or a line height on the same label, then neither: NitroUI’s text again', async () => {
  let root: unknown
  const tree = (className: string) => (
    <View ref={(r: unknown) => { root = r }}>
      <Text className={className}>Some words</Text>
    </View>
  )
  const read = () => (JSON.parse(probe.read(root as never)) as NativeView).children![0] as Read
  const r = await render(tree('nbp-plain nbp-upper nbp-tall'))
  await waitFor(() => expect(root).toBeDefined())
  expect(read().text.string).toBe('SOME WORDS')
  expect(read().text.spans).toBeGreaterThan(0)
  await r.rerender(tree('nbp-plain'))
  await waitFor(() => expect(read().text.string).toBe('Some words'))
  expect(read().text.spans).toBe(0)
  expect(read().text.pointSize).toBe(18)
})

// The painter applies a label's styles again outside a layout pass (the color scheme changed). Styles that didn't
// change must not ask the label for a layout: a request made while an activity is being made again stayed pending,
// and NitroUI's splash screen holds the new activity's window while one is (part of the gallery's black screen after
// the scheme changed twice). The check is synchronous: no layout pass runs between the painter's work and the
// reading.
it('the painter applying unchanged styles again asks no label for a layout', async () => {
  let root: unknown
  const pending = () => JSON.parse(probe.pendingLayout(root as never)) as { class: string; text?: string }[]
  await render(
    <View ref={(r: unknown) => { root = r }}>
      <Text className="nbp-plain nbp-ff">Row 1</Text>
    </View>,
  )
  await waitFor(() => expect(root).toBeDefined())
  await waitFor(() => expect(pending()).toEqual([]))
  probe.colorSchemeChanged()
  expect(pending()).toEqual([])
})

// The layout's text rule (docs/internals/TAFFY-PERF.md): a text that tells its min-content width (nucss's Text) is
// asked in its layout for its content size at most W wide, and the engine answers with its measurement exactly W
// wide. That holds when NitroUI's label gives the same height at most W wide as exactly W wide. This canary calls the
// label's own measure function (the probe, through `nuc_node_measure`) both ways: if NitroUI changes its label so
// that they differ, it fails, on iOS and on Android.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { Text, View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import './bench-probe.css'

const probe = new CssProbe()
const UNDEFINED = 0
const EXACTLY = 1
const AT_MOST = 2

const texts: [string, string][] = [
  ['nbp-m16', 'Short'],
  ['nbp-m16', 'A title of three words'],
  ['nbp-m13', 'A subtitle of eight words that wraps onto more lines in a narrow box'],
  ['nbp-m13', 'Unbreakable_word_longer_than_the_narrow_boxes_are_wide and more'],
  ['nbp-m16 nbp-clamp', 'Clamped to two lines: a long text that would take four or five lines in the narrowest boxes'],
  ['nbp-m16 nbp-nowrap', 'One line without wrapping, wider than the narrow boxes'],
  ['nbp-m13', 'Line\nbreaks\nin the text'],
]
const widths = [40, 90, 150, 240, 360]

it("NitroUI's label: the height at most W wide is the height exactly W wide", async () => {
  const views: unknown[] = []
  await render(
    <View className="nbp-measure">
      {texts.map(([className, text], i) => (
        <Text key={i} className={className} ref={(r: unknown) => { views[i] = r }}>
          {text}
        </Text>
      ))}
    </View>,
  )
  await waitFor(() => expect(views.filter(Boolean).length).toBe(texts.length))
  const mismatches: string[] = []
  texts.forEach(([className, text], i) => {
    const view = views[i] as never
    for (const w of widths) {
      const exact = probe.measure(view, w, EXACTLY, Number.NaN, UNDEFINED)
      expect(exact.length).toBe(2)
      const [, h] = exact as [number, number]
      // At most W, height open (a tall box) and bounded by exactly the measured height (the box layout gives).
      for (const [bound, mode] of [[1e6, AT_MOST], [h, AT_MOST]] as const) {
        const [, hm] = probe.measure(view, w, mode, bound, mode) as [number, number]
        if (Math.abs(hm - h) > 0.01) mismatches.push(`${className} "${text.slice(0, 24)}" W ${w}: exactly ${h}, at most ${hm} (bound ${bound})`)
      }
    }
  })
  expect(mismatches).toEqual([])
})

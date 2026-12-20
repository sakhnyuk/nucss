// `@font-face` in the app: the stylesheet Chrome renders in conformance/css/fonts.ts (fonts-probe.css; the faces of
// scripts/gen-test-fonts.py differ in advance width, so a text's width says which face drew it), rendered with
// nucss's components. Each text is read right after its first render: it has its face's width on its first
// layout (the faces are registered when the `.css` module runs, before any render), with no fallback font first.
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { Text, View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import { nativeFrame, type NativeView } from '../../conformance/css/values'
import regular from './fonts/NucTest-Regular.ttf'
import bold from './fonts/NucTest-Bold.ttf'
import probeFile from './fonts/probe.json'
import './fonts-probe.css'

interface Case { name: string; className: string; text: string; em: number; size: number; inherit?: boolean; slanted?: boolean; listFallback?: boolean }

const probe = new CssProbe()
const cases = (probeFile as { cases: Case[] }).cases

/** The text's frame and what its own measure function gives unconstrained, right after the first render. */
async function first(c: Case): Promise<{ frame: number[]; measured: number[]; scale: number; android: boolean; apiLevel: number }> {
  let root: unknown
  let text: unknown
  await render(
    <View className={c.inherit === true ? `ffh-row ff ${c.className}` : 'ffh-row'} ref={(r: unknown) => { root = r }}>
      <Text className={c.inherit === true ? undefined : `ff ${c.className}`} ref={(r: unknown) => { text = r }}>{c.text}</Text>
    </View>,
  )
  await waitFor(() => expect(text).toBeDefined())
  const read = JSON.parse(probe.read(root as never)) as NativeView
  return { frame: nativeFrame(read.children![0]!), measured: probe.measure(text as never, 0, 0, 0, 0) as number[], scale: read.pixelScale ?? 1, android: read.android !== undefined, apiLevel: read.apiLevel ?? 0 }
}

it('every text of the probe has its face\'s width and a line of 1em on its first layout', async () => {
  const bad: string[] = []
  for (const c of cases) {
    const { frame, measured, scale, android, apiLevel } = await first(c)
    // A typeface takes the list's other `@font-face` families as its fallbacks from Android 10 (API 29); below it a
    // character the first family lacks is the system's.
    if (android && c.listFallback === true && apiLevel < 29) continue
    const width = c.em * c.size
    // The label's own measure gives a size on the device's pixels, rounded up (at most a pixel over), and a text's
    // frame is that size rounded up after its position is snapped (at most one more).
    const px = 1 / scale
    // Android lays out each glyph advance on whole pixels: FreeType variable-font hinting truncates fractional advances
    // downward (up to 1 px per glyph, e.g. 23.625 -> 23 px at 2.625x) while rounding can add up to 0.5 px per glyph,
    // and from Android 15 a text's width includes ink drawn past its advances (synthesized slant widens by tan(14deg)).
    const glyphs = [...c.text].length
    const looseUnder = android ? px * glyphs : 0
    const looseOver = android ? (0.5 * px * glyphs) + (c.slanted === true ? 0.25 * c.size : 0) : 0
    const measuredSo = measured[0]! >= width - looseUnder - 0.01 && measured[0]! <= width + looseOver + px + 0.01
    const wide = frame[2]! >= measured[0]! - 0.01 && frame[2]! <= measured[0]! + px + 0.01
    const high = frame[3]! >= c.size - 0.01 && frame[3]! <= c.size + 2 * px + 0.01
    if (!wide || !high || !measuredSo) bad.push(`${c.name} (.${c.className}): frame ${frame[2]} x ${frame[3]}, measured ${measured[0]}, expected ${width} x ${c.size}`)
  }
  expect(bad).toEqual([])
})

it('a face registered after its text is on screen (a stylesheet reached through import(), a hot update) restyles and measures the text again', async () => {
  let root: unknown
  await render(
    <View className="ffh-row" ref={(r: unknown) => { root = r }}>
      <Text className="ffl-late">abcde</Text>
    </View>,
  )
  await waitFor(() => expect(root).toBeDefined())
  const width = () => nativeFrame((JSON.parse(probe.read(root as never)) as NativeView).children![0]!)[2]!
  // The rule is there (one stylesheet for the app), the family's face is not yet: the next family of the list, the
  // regular face of NucTest, 0.5em a letter.
  expect(Math.abs(width() - 50)).toBeLessThanOrEqual(1)
  await import('./fonts-late-probe.css')
  // Its module ran: the face is NucTest's bold file, 0.6em a letter, with no render and no new props.
  await waitFor(() => expect(Math.abs(width() - 60)).toBeLessThanOrEqual(1))
})

it('nested Text measures an imported font on first render and after the font prop changes', async () => {
  let label: unknown
  for (const [font, width] of [[regular, 50], [bold, 60], [regular, 50]] as const) {
    await render(
      <View className="ffh-row">
        <Text font={font} fontSize={20} ref={(r: unknown) => { label = r }}>ab<Text>cde</Text></Text>
      </View>,
    )
    await waitFor(() => expect(label).toBeDefined())
    const measured = probe.measure(label as never, 0, 0, 0, 0)
    expect(Math.abs(measured[0]! - width)).toBeLessThanOrEqual(1)
  }
})

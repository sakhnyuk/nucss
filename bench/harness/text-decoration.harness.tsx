// Decoration lines of a text and of its nested texts, as DRAWN: the label is drawn into a bitmap (the probe's
// `sample`) and a column of pixels is read where the string has only spaces — glyphs leave nothing there, so a
// pixel that isn't the background is a decoration line, and where it lies in the label's height says which.
//
// A label's style values read back (text-runs.harness.tsx) can say "underline" while nothing is drawn: on Android
// an underline in a color of its own is a line of a thickness the painter gives, and a thickness of 0 draws nothing.
import type { ReactNode } from 'react'
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { Text, View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import { nativeFrame, type NativeView } from '../../conformance/css/values'
import './text-decoration-probe.css'

const probe = new CssProbe()

/** Two letters, ten spaces, two letters: the middle of its width is blank but for a decoration line. */
const BLOCK = 'aa' + ' '.repeat(10) + 'aa'

type Ink = { at: number; r: number; g: number; b: number }

/** Whether the label read last is Android's. */
let android = false

/**
 * A label of three blocks with a space between them (the blocks are equally wide: the same letters in one font):
 * for each block, the pixels that aren't white in the column through its middle, top to bottom; `at` is the
 * pixel's place in the label's height, 0 the top and 1 the bottom.
 */
async function drawn(element: ReactNode, blocks: 1 | 3 = 3): Promise<Ink[][]> {
  let root: unknown
  await render(
    <View className="td-col" ref={(r: unknown) => { root = r }}>
      {element}
    </View>,
  )
  await waitFor(() => expect(root).toBeDefined())
  const read = () => (JSON.parse(probe.read(root as never)) as NativeView).children as NativeView[]
  await waitFor(() => expect(nativeFrame(read()[0]!)[2]).toBeGreaterThan(40))
  android = read()[0]!.android !== undefined
  const [x, y, width, height] = nativeFrame(read()[0]!)
  const column = (cx: number): Ink[] => {
    const out: Ink[] = []
    for (let dy = 0.2; dy < height; dy += 0.4) {
      const argb = probe.sample(root as never, x + cx, y + dy)
      if (argb < 0) continue
      const [r, g, b] = [(argb >>> 16) & 0xff, (argb >>> 8) & 0xff, argb & 0xff]
      if (r + g + b < 3 * 255 - 90) out.push({ at: dy / height, r, g, b })
    }
    return out
  }
  const columns = () => (blocks === 1 ? [column(width / 2)] : [column(width / 6), column(width / 2), column((5 * width) / 6)])
  // The painter styles the label after the commit: read until two readings in a row agree.
  let last = columns()
  for (let i = 0; i < 6; i++) {
    await new Promise((done) => setTimeout(done, 60))
    const next = columns()
    if (JSON.stringify(next) === JSON.stringify(last)) return next
    last = next
  }
  return last
}

/** Where a line lies in a label of one line at `line-height: normal`. */
const UNDER = (i: Ink) => i.at > 0.74
const THROUGH = (i: Ink) => i.at > 0.38 && i.at < 0.72
const OVER = (i: Ink) => i.at < 0.24
const BLACK = (i: Ink) => i.r < 110 && i.g < 110 && i.b < 110
const RED = (i: Ink) => i.r > 170 && i.g < 110 && i.b < 110
const BLUE = (i: Ink) => i.b > 170 && i.r < 110 && i.g < 110

function expectLine(column: Ink[], where: (i: Ink) => boolean, color: (i: Ink) => boolean, what: string) {
  if (column.length === 0) throw new Error(`${what}: nothing is drawn`)
  if (!column.every(where)) throw new Error(`${what}: drawn elsewhere, ${JSON.stringify(column)}`)
  if (!column.some(color)) throw new Error(`${what}: in another color, ${JSON.stringify(column)}`)
}

it('a nested text’s underline is drawn under it, and only under it', async () => {
  const [left, middle, right] = await drawn(
    <Text className="td-p">{BLOCK} <Text className="td-u">{BLOCK}</Text> {BLOCK}</Text>,
  )
  expectLine(middle!, UNDER, BLACK, 'the underline of the nested text')
  expect(left).toEqual([])
  expect(right).toEqual([])
}, 60000)

it('a nested text’s underline is its color, or the text-decoration-color it declares', async () => {
  const [, blue] = await drawn(
    <Text className="td-p">{BLOCK} <Text className="td-u td-blue">{BLOCK}</Text> {BLOCK}</Text>,
  )
  expectLine(blue!, UNDER, BLUE, 'a blue nested text’s underline')
  const [, red] = await drawn(
    <Text className="td-p">{BLOCK} <Text className="td-red">{BLOCK}</Text> {BLOCK}</Text>,
  )
  expectLine(red!, UNDER, RED, 'an underline with text-decoration-color')
}, 60000)

it('a nested text’s line-through is drawn through it', async () => {
  const [left, middle] = await drawn(
    <Text className="td-p">{BLOCK} <Text className="td-s">{BLOCK}</Text> {BLOCK}</Text>,
  )
  expectLine(middle!, THROUGH, BLACK, 'the line-through of the nested text')
  expect(left).toEqual([])
}, 60000)

it('a nested text’s line-through with text-decoration-color: the color on iOS, the text’s on Android', async () => {
  // Android's line through a text has no color of its own (docs/TEXT.md).
  const [, middle] = await drawn(
    <Text className="td-p">{BLOCK} <Text className="td-s td-ink">{BLOCK}</Text> {BLOCK}</Text>,
  )
  expectLine(middle!, THROUGH, android ? BLACK : RED, 'a line-through with text-decoration-color')
}, 60000)

it('a nested text’s underline runs under the texts inside it, in its own color', async () => {
  // The middle block's four middle spaces are a blue text inside the underlined one.
  const [left, middle] = await drawn(
    <Text className="td-p">
      {BLOCK} <Text className="td-u">{'aa   '}<Text className="td-blue">{'    '}</Text>{'   aa'}</Text> {BLOCK}
    </Text>,
  )
  expectLine(middle!, UNDER, BLACK, 'the outer nested text’s underline under the inner one')
  expect(left).toEqual([])
}, 60000)

it('a text’s own underline runs under its nested texts; none on one of them doesn’t remove it', async () => {
  const [left, middle, right] = await drawn(
    <Text className="td-p td-u">{BLOCK} <Text className="td-blue td-none">{BLOCK}</Text> {BLOCK}</Text>,
  )
  expectLine(left!, UNDER, BLACK, 'the text’s underline before its nested text')
  expectLine(middle!, UNDER, BLACK, 'the text’s underline under its nested text')
  expectLine(right!, UNDER, BLACK, 'the text’s underline after its nested text')
}, 60000)

it('a text without nested texts: underline, line-through, overline and an underline offset are drawn', async () => {
  const [under] = await drawn(<Text className="td-p td-u">{BLOCK}</Text>, 1)
  expectLine(under!, UNDER, BLACK, 'underline')
  const [through] = await drawn(<Text className="td-p td-s">{BLOCK}</Text>, 1)
  expectLine(through!, THROUGH, BLACK, 'line-through')
  const [over] = await drawn(<Text className="td-p td-o">{BLOCK}</Text>, 1)
  expectLine(over!, OVER, BLACK, 'overline')
  const [low] = await drawn(<Text className="td-p td-low">{BLOCK}</Text>, 1)
  expectLine(low!, UNDER, BLACK, 'an underline with text-underline-offset')
  const [red] = await drawn(<Text className="td-p td-red">{BLOCK}</Text>, 1)
  expectLine(red!, UNDER, RED, 'an underline with text-decoration-color')
}, 60000)

it('nothing is drawn where no decoration is declared', async () => {
  const columns = await drawn(<Text className="td-p">{BLOCK} <Text className="td-blue">{BLOCK}</Text> {BLOCK}</Text>)
  expect(columns).toEqual([[], [], []])
}, 60000)

// End-to-end RTL verification in the real app on iOS and Android:
// - `dir="rtl"` / CSS `direction: rtl` flex & grid layout and runtime toggles
// - `documentElement.dir` dynamic switching & `:dir(rtl)` / `:dir(ltr)` matching
// - logical inline properties (`padding-inline-*`, `border-inline-start`, `border-start-start-radius`) & order conflicts
// - `dir="auto"` (UAX #9 P2/P3) on plain and rich `<Text>`
// - `text-align: start | end | left | right` on plain `<Text>` and rich `<Text>`
// - bidi hit-testing on nested `<Text onPress>` inside RTL mixed paragraphs
// - RTL horizontal `<ScrollView>` initial right-edge offset, scrolling left, and toggling back to LTR
import { useState } from 'react'
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { documentElement, ScrollView, Text, View, type Dir } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import { nativeFrame, type NativeView } from '../../conformance/css/values'
import './rtl-probe.css'

const probe = new CssProbe()
const NO_BARS = { showsVerticalScrollIndicator: false, showsHorizontalScrollIndicator: false }
const settled = () => new Promise<void>((resolve) => setTimeout(resolve, 120))

type Run = { start: number; end: number; color?: unknown }
type Label = NativeView & {
  text?: {
    string: string
    alignment?: number
    paragraphDirection?: number
    textDirection?: number
    baseWritingDirection?: number
    semanticContentAttribute?: number
    runs?: Run[]
  }
}

function at(label: Label, offset: number): Run {
  const run = label.text!.runs!.find((r) => r.start <= offset && offset < r.end)
  if (run === undefined) throw new Error(`no run at ${offset} in ${JSON.stringify(label.text)}`)
  return run
}

function nearestRgb(argb: number): string {
  if (argb < 0) return 'outside'
  const [r, g, b] = [(argb >>> 16) & 255, (argb >>> 8) & 255, argb & 255]
  const palette: [string, number, number, number][] = [
    ['red', 255, 0, 0],
    ['green', 0, 255, 0],
    ['blue', 0, 0, 255],
    ['white', 255, 255, 255],
    ['black', 0, 0, 0],
  ]
  for (const [name, nr, ng, nb] of palette) {
    if (Math.abs(r - nr) + Math.abs(g - ng) + Math.abs(b - nb) <= 24) return name
  }
  return '#' + (argb >>> 0).toString(16).padStart(8, '0').slice(2)
}

it('lays out flex and grid right-to-left under dir="rtl" and CSS direction: rtl, and flips on toggle', async () => {
  let setDir: ((d: Dir) => void) | undefined
  let root: unknown

  function Demo() {
    const [dir, set] = useState<Dir>('rtl')
    setDir = set
    return (
      <View className="rtl-root" ref={(r: unknown) => { root = r }}>
        <View className="rtl-row" dir={dir}>
          <View className="rtl-a" />
          <View className="rtl-b" />
        </View>
        <View className="rtl-row rtl-css-dir">
          <View className="rtl-a" />
          <View className="rtl-b" />
        </View>
        <View className="rtl-grid" dir={dir}>
          <View className="rtl-a" />
          <View className="rtl-b" />
        </View>
      </View>
    )
  }

  await render(<Demo />)
  await waitFor(() => expect(root).toBeDefined())
  const read = () => (JSON.parse(probe.read(root as never)) as NativeView).children as NativeView[]

  // In RTL (row width 240): a(60) at x=180, b(80) at x=100.
  await waitFor(() => {
    const [row, cssRow, grid] = read()
    const [a, b] = row!.children as NativeView[]
    expect(Math.round(nativeFrame(a!)[0]!)).toBe(180)
    expect(Math.round(nativeFrame(b!)[0]!)).toBe(100)
    const [ca, cb] = cssRow!.children as NativeView[]
    expect(Math.round(nativeFrame(ca!)[0]!)).toBe(180)
    expect(Math.round(nativeFrame(cb!)[0]!)).toBe(100)
    // Grid (width 200, cols 70px 90px): track 0 is [130..200], item a(60) start-aligned in RTL at x=140;
    // track 1 is [40..130], item b(80) start-aligned in RTL at x=50.
    const [ga, gb] = grid!.children as NativeView[]
    expect(Math.round(nativeFrame(ga!)[0]!)).toBe(140)
    expect(Math.round(nativeFrame(gb!)[0]!)).toBe(50)
  })

  // Toggle to LTR: a at x=0, b at x=60; grid col0 at x=0, col1 at x=70.
  setDir!('ltr')
  await waitFor(() => {
    const [row, , grid] = read()
    const [a, b] = row!.children as NativeView[]
    expect(Math.round(nativeFrame(a!)[0]!)).toBe(0)
    expect(Math.round(nativeFrame(b!)[0]!)).toBe(60)
    const [ga, gb] = grid!.children as NativeView[]
    expect(Math.round(nativeFrame(ga!)[0]!)).toBe(0)
    expect(Math.round(nativeFrame(gb!)[0]!)).toBe(70)
  })
})

it('resolves logical inline properties and declaration order under RTL, and follows documentElement.dir', async () => {
  let root: unknown
  try {
    documentElement.dir = 'rtl'
    await render(
      <View className="rtl-root" ref={(r: unknown) => { root = r }}>
        <View className="rtl-logical">
          <View className="rtl-logical-child" />
        </View>
        <View className="rtl-order-conflict">
          <View className="rtl-logical-child" />
        </View>
        <View className="rtl-dir-sel" />
      </View>,
    )
    await waitFor(() => expect(root).toBeDefined())
    const read = () => (JSON.parse(probe.read(root as never)) as NativeView).children as NativeView[]

    // Under documentElement.dir = 'rtl':
    // - rtl-logical (width 200): border-inline-start -> right 8px, padding-inline-start -> right 30px, padding-inline-end -> left 10px
    //   => child starts at x=10, width = 200 - 10 - 30 - 8 = 152.
    // - rtl-order-conflict: padding-left: 40px (left=40), padding-inline-start: 10px -> right=10 => child x=40, width=150.
    // - rtl-dir-sel: matches :dir(rtl) -> width=180, height=20.
    await waitFor(() => {
      const [logical, conflict, sel] = read()
      const lc = (logical!.children as NativeView[])[0]!
      const cc = (conflict!.children as NativeView[])[0]!
      expect(Math.round(nativeFrame(lc)[0]!)).toBe(10)
      expect(Math.round(nativeFrame(lc)[2]!)).toBe(152)
      expect(Math.round(nativeFrame(cc)[0]!)).toBe(40)
      expect(Math.round(nativeFrame(cc)[2]!)).toBe(150)
      expect(Math.round(nativeFrame(sel!)[2]!)).toBe(180)
      expect(Math.round(nativeFrame(sel!)[3]!)).toBe(20)
    })

    // Switch documentElement.dir back to 'ltr':
    // - rtl-logical: border-inline-start -> left 8px, padding-inline-start -> left 30px, padding-inline-end -> right 10px => child x=38, width=152.
    // - rtl-order-conflict: padding-inline-start (10px) comes AFTER padding-left (40px) and both map to left -> left=10, width=190.
    // - rtl-dir-sel: matches :dir(ltr) -> width=100, height=30.
    documentElement.dir = 'ltr'
    await waitFor(() => {
      const [logical, conflict, sel] = read()
      const lc = (logical!.children as NativeView[])[0]!
      const cc = (conflict!.children as NativeView[])[0]!
      expect(Math.round(nativeFrame(lc)[0]!)).toBe(38)
      expect(Math.round(nativeFrame(lc)[2]!)).toBe(152)
      expect(Math.round(nativeFrame(cc)[0]!)).toBe(10)
      expect(Math.round(nativeFrame(cc)[2]!)).toBe(190)
      expect(Math.round(nativeFrame(sel!)[2]!)).toBe(100)
      expect(Math.round(nativeFrame(sel!)[3]!)).toBe(30)
    })
  } finally {
    documentElement.removeAttribute('dir')
  }
})

it('resolves dir="auto" via UAX #9 P2/P3 on plain and rich Text', async () => {
  let setText: ((s: string) => void) | undefined
  let root: unknown

  function AutoDemo() {
    const [s, set] = useState('123 مرحبا')
    setText = set
    return (
      <View className="rtl-root" ref={(r: unknown) => { root = r }}>
        <Text className="rtl-auto-text" dir="auto">{s}</Text>
        <Text className="rtl-auto-text" dir="auto">123 <Text>שלום</Text></Text>
        <Text className="rtl-auto-text" dir="auto">123 Hello</Text>
      </View>
    )
  }

  await render(<AutoDemo />)
  await waitFor(() => expect(root).toBeDefined())
  const read = () => (JSON.parse(probe.read(root as never)) as NativeView).children as NativeView[]

  await waitFor(() => {
    const [plain, rich, latin] = read()
    expect(Math.round(nativeFrame(plain!)[2]!)).toBe(260)
    expect(Math.round(nativeFrame(rich!)[2]!)).toBe(260)
    expect(Math.round(nativeFrame(latin!)[2]!)).toBe(200)
  })

  // Changing text from Arabic to Latin flips :dir(rtl) -> :dir(ltr).
  setText!('456 World')
  await waitFor(() => {
    const [plain] = read()
    expect(Math.round(nativeFrame(plain!)[2]!)).toBe(200)
  })
})

it('aligns plain and rich Text right under dir="rtl" (start/right) and left for end/left', async () => {
  let box: unknown
  await render(
    <View className="rtl-align-box" dir="rtl" ref={(r: unknown) => { box = r }}>
      <Text className="rtl-align-text rtl-align-start">██</Text>
      <Text className="rtl-align-text rtl-align-end">██</Text>
      <Text className="rtl-align-text rtl-align-left">██</Text>
      <Text className="rtl-align-text rtl-align-right">██</Text>
      <Text className="rtl-align-text rtl-align-start">
        <Text>██</Text>
      </Text>
      <Text className="rtl-align-text rtl-align-end">
        <Text>██</Text>
      </Text>
    </View>,
  )
  await waitFor(() => expect(box).toBeDefined())
  const read = () => (JSON.parse(probe.read(box as never)) as NativeView).children as NativeView[]
  await waitFor(() => expect(read().length).toBe(6))

  // Sample horizontal pixel strips on each row to check whether ink is near the right edge or left edge.
  const hasInk = (y: number, xStart: number, xEnd: number): boolean => {
    for (let x = xStart; x <= xEnd; x += 4) {
      if (nearestRgb(probe.sample(box as never, x, y)) !== 'white') return true
    }
    return false
  }

  await waitFor(() => {
    const children = read()
    // 0: plain start (RTL -> right), 1: plain end (RTL -> left), 2: plain left, 3: plain right,
    // 4: rich start (RTL -> right), 5: rich end (RTL -> left)
    const expectRight = [true, false, false, true, true, false]
    for (let i = 0; i < children.length; i++) {
      const [, y, , h] = nativeFrame(children[i]!)
      const midY = y! + h! / 2
      const leftInk = hasInk(midY, 2, 40)
      const rightInk = hasInk(midY, 200, 238)
      if (expectRight[i]) {
        expect(rightInk).toBe(true)
        expect(leftInk).toBe(false)
      } else {
        expect(leftInk).toBe(true)
        expect(rightInk).toBe(false)
      }
    }
  })
})

it('hit-tests nested Text onPress inside mixed RTL paragraph accurately', async () => {
  const pressed: string[] = []
  let root: unknown
  // Mixed RTL paragraph: Arabic starts on the right, embedded English link in the middle/left, Arabic continues.
  await render(
    <View className="rtl-root" dir="rtl" ref={(r: unknown) => { root = r }}>
      <Text className="rtl-hit-para" onPress={() => pressed.push('para')}>
        مرحبا بالعالم{' '}
        <Text className="rtl-hit-link" onPress={() => pressed.push('link')}>
          CLICKHERE
        </Text>{' '}
        نهاية
      </Text>
    </View>,
  )
  await waitFor(() => expect(root).toBeDefined())
  const read = () => (JSON.parse(probe.read(root as never)) as NativeView).children as Label[]
  await waitFor(() => expect(read()[0]?.text?.string).toContain('CLICKHERE'))

  const [paraX, paraY, width, height] = nativeFrame(read()[0]!)
  const y = paraY! + Math.min(14, height! / 2)
  // On Android, probe.press dispatches real touches through the window's hit path; on iOS it returns false.
  // Right edge of the RTL paragraph holds "مرحبا" (outer paragraph, NOT the embedded link).
  if (!probe.press(root as never, paraX! + width! - 10, y, true)) return
  probe.press(root as never, paraX! + width! - 10, y, false)
  await waitFor(() => expect(pressed).toEqual(['para']))

  // Scan across the first line inside the paragraph to locate the embedded link's horizontal coordinate.
  const linkOffset = read()[0]!.text!.string.indexOf('CLICKHERE') + 2
  const normalColor = at(read()[0]!, linkOffset).color
  let linkHitX: number | undefined
  for (let x = paraX! + 20; x < paraX! + width! - 20; x += 12) {
    probe.press(root as never, x, y, true)
    const nowColor = at(read()[0]!, linkOffset).color
    probe.press(root as never, x, y, false)
    if (JSON.stringify(nowColor) !== JSON.stringify(normalColor)) {
      linkHitX = x
      break
    }
  }
  expect(linkHitX).toBeDefined()
  // Now verify clean presses: outer Arabic text on the right -> 'para', embedded link -> 'link' + ':active'.
  pressed.length = 0
  probe.press(root as never, paraX! + width! - 10, y, true)
  probe.press(root as never, paraX! + width! - 10, y, false)
  await waitFor(() => expect(pressed).toEqual(['para']))

  probe.press(root as never, linkHitX!, y, true)
  await waitFor(() => expect(at(read()[0]!, linkOffset).color).not.toEqual(normalColor))
  probe.press(root as never, linkHitX!, y, false)
  await waitFor(() => expect(pressed).toEqual(['para', 'link']))
  await waitFor(() => expect(at(read()[0]!, linkOffset).color).toEqual(normalColor))
})

it('applies explicit RTL and nested LTR paragraph writing direction on plain and rich Text', async () => {
  let box: unknown
  await render(
    <View className="rtl-align-box" dir="rtl" ref={(r: unknown) => { box = r }}>
      <Text className="rtl-align-text">Hello عالم</Text>
      <Text className="rtl-align-text">
        Hello <Text>عالم</Text>
      </Text>
      <Text className="rtl-align-text" dir="ltr">
        عالم Hello
      </Text>
      <Text className="rtl-align-text" dir="ltr">
        عالم <Text>Hello</Text>
      </Text>
    </View>,
  )
  await waitFor(() => expect(box).toBeDefined())
  const read = () => (JSON.parse(probe.read(box as never)) as NativeView).children as Label[]

  await waitFor(() => {
    const [plainRtl, richRtl, plainLtr, richLtr] = read()
    expect(plainRtl?.text?.string).toBe('Hello عالم')
    expect(richRtl?.text?.string).toBe('Hello عالم')
    expect(plainLtr?.text?.string).toBe('عالم Hello')
    expect(richLtr?.text?.string).toBe('عالم Hello')

    if (plainRtl?.text?.paragraphDirection !== undefined) {
      // Android: Layout.DIR_RIGHT_TO_LEFT (-1) for RTL even on Latin-first text,
      // and Layout.DIR_LEFT_TO_RIGHT (+1) for explicit dir="ltr" even on Arabic-first text.
      expect(plainRtl.text.paragraphDirection).toBe(-1)
      expect(richRtl?.text?.paragraphDirection).toBe(-1)
      expect(plainLtr?.text?.paragraphDirection).toBe(1)
      expect(richLtr?.text?.paragraphDirection).toBe(1)
    } else {
      // iOS: NSWritingDirection (.leftToRight = 0, .rightToLeft = 1),
      // UISemanticContentAttribute (.forceLeftToRight = 3, .forceRightToLeft = 4),
      // NSTextAlignment (.left = 0, .right = 2).
      expect(plainRtl?.text?.baseWritingDirection).toBe(1)
      expect(plainRtl?.text?.semanticContentAttribute).toBe(4)
      expect(plainRtl?.text?.alignment).toBe(2)
      expect(richRtl?.text?.baseWritingDirection).toBe(1)
      expect(richRtl?.text?.semanticContentAttribute).toBe(4)
      expect(richRtl?.text?.alignment).toBe(2)

      expect(plainLtr?.text?.baseWritingDirection).toBe(0)
      expect(plainLtr?.text?.semanticContentAttribute).toBe(3)
      expect(plainLtr?.text?.alignment).toBe(0)
      expect(richLtr?.text?.baseWritingDirection).toBe(0)
      expect(richLtr?.text?.semanticContentAttribute).toBe(3)
      expect(richLtr?.text?.alignment).toBe(0)
    }
  })
})

it('starts an RTL horizontal ScrollView at its right edge, re-anchors on growth, and resets on LTR toggle', async () => {
  let setDir: ((d: Dir) => void) | undefined
  let setExtra: ((n: number) => void) | undefined
  const refs: { wrap?: unknown; scroll?: unknown } = {}

  function ScrollDemo() {
    const [dir, set] = useState<Dir>('rtl')
    const [extra, setEx] = useState(0)
    setDir = set
    setExtra = setEx
    return (
      <View className="rtl-scroll-wrap" ref={(r: unknown) => { refs.wrap = r }}>
        <ScrollView className="rtl-scroll" dir={dir} {...NO_BARS} ref={(r: unknown) => { refs.scroll = r }}>
          <View className="rtl-scroll-first" />
          <View className="rtl-scroll-mid" />
          <View className="rtl-scroll-mid" />
          {extra > 0 && <View className="rtl-scroll-mid" />}
          <View className="rtl-scroll-last" />
        </ScrollView>
      </View>
    )
  }

  await render(<ScrollDemo />)
  await waitFor(() => expect(probe.scrollState(refs.scroll as never).length).toBe(6))
  const state = () => {
    const [x, y, rangeX, rangeY, canX, canY] = probe.scrollState(refs.scroll as never) as number[]
    return { x: x!, y: y!, rangeX: rangeX!, rangeY: rangeY!, canX: canX === 1, canY: canY === 1 }
  }

  // Viewport inner width is 180 (200 - 2*10 border), 4 children * 100 = 400 -> rangeX = 220.
  // In RTL, initial scrollX starts at rangeX (~220) so the first (red) child is visible on the right.
  await waitFor(() => {
    const s = state()
    expect(s.rangeX).toBeGreaterThan(200)
    expect(Math.abs(s.x - s.rangeX)).toBeLessThanOrEqual(2)
  })
  await settled()
  // Inside the right edge (just left of the 10px green border): red (first child).
  expect(nearestRgb(probe.sample(refs.wrap as never, 170, 50))).toBe('red')

  // Growing content while still at the start edge shifts all children and re-anchors to the new right edge (~320).
  setExtra!(1)
  await waitFor(() => {
    const s = state()
    expect(s.rangeX).toBeGreaterThan(300)
    expect(Math.abs(s.x - s.rangeX)).toBeLessThanOrEqual(2)
  })
  await settled()
  expect(nearestRgb(probe.sample(refs.wrap as never, 170, 50))).toBe('red')

  // Scroll left to x=0: last (blue) child is visible on the left.
  probe.scrollTo(refs.scroll as never, 0, 0, false)
  await waitFor(() => expect(state().x).toBeLessThanOrEqual(2))
  await settled()
  expect(nearestRgb(probe.sample(refs.wrap as never, 30, 50))).toBe('blue')

  // Toggle back to LTR: offset resets to 0 and red (first child) is now on the left.
  probe.scrollTo(refs.scroll as never, state().rangeX, 0, false)
  await waitFor(() => expect(state().x).toBeGreaterThan(250))
  setDir!('ltr')
  await waitFor(() => expect(state().x).toBeLessThanOrEqual(2))
  await settled()
  expect(nearestRgb(probe.sample(refs.wrap as never, 30, 50))).toBe('red')
})

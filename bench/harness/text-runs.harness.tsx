// Nested texts: a `Text` inside a `Text`, written directly or rendered by a component, is a run of one paragraph —
// one native label, the run's CSS on its range of the label's string, the label measured with it.
import { Component, useState, type ReactNode } from 'react'
import { expect, it, render, waitFor } from 'nitro-ui-harness'
import { Text, View } from '@nucss/nitro-ui'
import { CssProbe } from '@nucss/bench'
import { nativeFrame, type NativeView } from '../../conformance/css/values'
import './text-runs-probe.css'

const probe = new CssProbe()

type Run = {
  start: number
  end: number
  pointSize?: number
  weight?: number
  italic?: boolean
  color?: unknown
  background?: unknown
  underline?: boolean
}
type Label = NativeView & { text?: { string: string; runs?: Run[] } }

/** A component that renders a text: nesting must work through it, as in React Native. */
function Bold({ children }: { children: ReactNode }) {
  return <Text className="tr-b">{children}</Text>
}

/** Two texts from one component. */
function Pair() {
  return (
    <>
      <Text className="tr-b">one</Text>
      <Text className="tr-link">two</Text>
    </>
  )
}

async function mount(element: ReactNode) {
  let root: unknown
  await render(
    <View className="tr-col" ref={(r: unknown) => { root = r }}>
      {element}
    </View>,
  )
  await waitFor(() => expect(root).toBeDefined())
  return () => (JSON.parse(probe.read(root as never)) as NativeView).children as Label[]
}

/** The run of the label's attributed text that holds the character at `offset`. */
function at(label: Label, offset: number): Run {
  const run = label.text!.runs!.find((r) => r.start <= offset && offset < r.end)
  if (run === undefined) throw new Error(`no run at ${offset} in ${JSON.stringify(label.text)}`)
  return run
}

it('nested texts are one label, each run styled on its range', async () => {
  const read = await mount(
    <Text className="tr-p">
      I accept the <Text className="tr-link">terms</Text> and <Bold>conditions</Bold>.
    </Text>,
  )
  await waitFor(() => expect(read()[0]?.text?.string).toBe('I accept the terms and conditions.'))
  const labels = read()
  expect(labels.length).toBe(1)
  const label = labels[0]!
  expect(label.children ?? []).toEqual([])
  // "I accept the " 0..13, "terms" 13..18, " and " 18..23, "conditions" 23..33, "." 33..34
  const plain = at(label, 2)
  const link = at(label, 14)
  const bold = at(label, 25)
  expect(plain.pointSize).toBe(15)
  expect(plain.underline ?? false).toBe(false)
  expect([link.start, link.end]).toEqual([13, 18])
  expect(link.underline).toBe(true)
  expect(link.color).not.toEqual(plain.color)
  expect(link.pointSize).toBe(15)
  expect([bold.start, bold.end]).toEqual([23, 33])
  expect(bold.weight! > plain.weight!).toBe(true)
  expect(bold.color).toEqual(plain.color)
  expect(at(label, 33).weight).toBe(plain.weight)
})

it('the label is measured with its runs', async () => {
  const read = await mount(
    <>
      <Text className="tr-q">I accept the terms and conditions.</Text>
      <Text className="tr-q">
        I accept the <Text>terms</Text> and <Text>conditions</Text>.
      </Text>
      <Text className="tr-q">
        I accept the <Text className="tr-b">terms</Text> and <Text className="tr-big">conditions</Text>.
      </Text>
    </>,
  )
  await waitFor(() => expect(read()[2]?.text?.string).toBe('I accept the terms and conditions.'))
  const [plain, same, styled] = read().map((l) => nativeFrame(l))
  // Runs that change nothing: the frame of the same text without them (the label of our own measures as NitroUI's).
  expect([same![2], same![3]]).toEqual([plain![2], plain![3]])
  // A bold word and a larger one: wider and taller.
  expect(styled![2]! > plain![2]!).toBe(true)
  expect(styled![3]! > plain![3]!).toBe(true)
})

it('a text with nested texts counts its lines as a text without them does', async () => {
  type Counted = { lineCount: number }
  const refs: { plain?: Counted; rich?: Counted; clamped?: Counted } = {}
  const words = 'one two three four five six seven eight nine ten eleven twelve'
  await render(
    <View className="tr-col">
      <Text layout={{ width: 120 }} ref={(r: unknown) => { refs.plain = r as Counted }}>{words}</Text>
      <Text layout={{ width: 120 }} ref={(r: unknown) => { refs.rich = r as Counted }}>
        one two three <Text>four five six</Text> seven eight nine ten eleven twelve
      </Text>
      <Text layout={{ width: 120 }} numberOfLines={1} ref={(r: unknown) => { refs.clamped = r as Counted }}>
        one two three <Text>four five six</Text> seven eight nine ten eleven twelve
      </Text>
    </View>,
  )
  await waitFor(() => expect(refs.plain?.lineCount ?? 0).toBeGreaterThan(1))
  await waitFor(() => expect(refs.rich!.lineCount).toBe(refs.plain!.lineCount))
  expect(refs.clamped!.lineCount).toBe(1)
})

it('runs nest: an inner run inherits from the outer one, and a selector sees runs as elements', async () => {
  const read = await mount(
    <Text className="tr-p">
      <Text>first</Text> <Text className="tr-link">go <Text className="tr-b">now</Text></Text>
    </Text>,
  )
  await waitFor(() => expect(read()[0]?.text?.string).toBe('first go now'))
  const label = read()[0]!
  // `.tr-p > Text:first-child`
  expect(at(label, 1).italic).toBe(true)
  expect(at(label, 7).italic ?? false).toBe(false)
  // "now" 9..12: bold, and the link's color and underline around it.
  const link = at(label, 6)
  const now = at(label, 10)
  expect(now.weight! > link.weight!).toBe(true)
  expect(now.color).toEqual(link.color)
  expect(now.underline).toBe(true)
})

it('a component may render several texts, or none, between the strings', async () => {
  function Nothing() {
    return null
  }
  const read = await mount(
    <Text className="tr-p">
      a <Pair /> b <Nothing /> c
    </Text>,
  )
  await waitFor(() => expect(read()[0]?.text?.string).toBe('a onetwo b  c'))
  const label = read()[0]!
  expect(at(label, 2).weight! > at(label, 0).weight!).toBe(true)
  expect(at(label, 6).underline).toBe(true)
})

it('a run that changes restyles its range in the same label', async () => {
  let toggle: (() => void) | undefined
  function Paragraph() {
    const [on, setOn] = useState(false)
    toggle = () => setOn(true)
    return (
      <Text className="tr-p">
        status: <Text className={on ? 'tr-on tr-b' : undefined}>{on ? 'failed' : 'ok'}</Text>
      </Text>
    )
  }
  const read = await mount(<Paragraph />)
  await waitFor(() => expect(read()[0]?.text?.string).toBe('status: ok'))
  const before = read()[0]!
  const [, , widthBefore] = nativeFrame(before)
  toggle!()
  await waitFor(() => expect(read()[0]?.text?.string).toBe('status: failed'))
  const after = read()[0]!
  expect(at(after, 9).color).not.toEqual(at(after, 0).color)
  expect(at(after, 9).weight! > at(after, 0).weight!).toBe(true)
  expect(nativeFrame(after)[2]! > widthBefore!).toBe(true)
})

it('a text gains and loses its nested texts', async () => {
  let set: ((n: number) => void) | undefined
  function Paragraph() {
    const [n, setN] = useState(0)
    set = setN
    return (
      <Text className="tr-p">
        tags:{Array.from({ length: n }, (_, i) => (
          <Text key={i} className={i % 2 === 0 ? 'tr-b' : 'tr-mark'}> #{i}</Text>
        ))}
      </Text>
    )
  }
  const read = await mount(<Paragraph />)
  await waitFor(() => expect(read()[0]?.text?.string).toBe('tags:'))
  set!(3)
  await waitFor(() => expect(read()[0]?.text?.string).toBe('tags: #0 #1 #2'))
  const label = read()[0]!
  expect(at(label, 6).weight! > at(label, 0).weight!).toBe(true)
  expect(at(label, 9).background).toBeDefined()
  set!(1)
  await waitFor(() => expect(read()[0]?.text?.string).toBe('tags: #0'))
  set!(0)
  await waitFor(() => expect(read()[0]?.text?.string).toBe('tags:'))
  expect(read().length).toBe(1)
})

// Presses. The probe makes a touch through the window's own path on Android; on iOS UIKit has no public way to make
// one (`press` is false there): the hit test and the recognizers are checked by hand.
it('a press on a nested text calls its handler, a press beside it the text’s own; :active shows while down', async () => {
  const pressed: string[] = []
  let root: unknown
  await render(
    <View className="tr-col" ref={(r: unknown) => { root = r }}>
      <Text className="tr-q" onPress={() => pressed.push('text')}>
        <Text className="tr-link tr-act" onPress={() => pressed.push('link')}>
          terms <Text className="tr-b">of service</Text>
        </Text>{' '}
        and the rest of it
      </Text>
    </View>,
  )
  await waitFor(() => expect(root).toBeDefined())
  const read = () => (JSON.parse(probe.read(root as never)) as NativeView).children as Label[]
  await waitFor(() => expect(read()[0]?.text?.string).toBe('terms of service and the rest of it'))
  const [, , width, height] = nativeFrame(read()[0]!)
  const y = height! / 2
  if (!probe.press(root as never, 8, y, true)) return
  // Down on the link: its `:active` color, on its bold part too (inherited).
  await waitFor(() => expect(at(read()[0]!, 1).color).not.toEqual(at(read()[0]!, 20).color))
  const active = at(read()[0]!, 1).color
  expect(at(read()[0]!, 8).color).toEqual(active)
  expect(pressed).toEqual([])
  probe.press(root as never, 8, y, false)
  await waitFor(() => expect(pressed).toEqual(['link']))
  await waitFor(() => expect(at(read()[0]!, 1).color).not.toEqual(active))
  // On the bold words inside the link: the link's handler, once.
  const boldX = width! * 0.3
  probe.press(root as never, boldX, y, true)
  probe.press(root as never, boldX, y, false)
  await waitFor(() => expect(pressed.length).toBe(2))
  // Beside the link: the text's own handler.
  probe.press(root as never, width! - 6, y, true)
  probe.press(root as never, width! - 6, y, false)
  await waitFor(() => expect(pressed.length).toBe(3))
  expect(pressed).toEqual(['link', 'link', 'text'])
})

// A string from a component inside a text. NitroUI's renderer has no text nodes outside a text component and stops
// the render there; in a development build (the tests' bundle is one) a text says which component did it.

/** A component that returns a string: an error inside a text. */
function Word() {
  return 'word'
}

/** A space between two texts in a fragment: the same error. */
function Spaced() {
  return (
    <>
      <Text className="tr-b">one</Text> <Text className="tr-link">two</Text>
    </>
  )
}

/** An error of the app's own inside a text. */
function Broken(): ReactNode {
  throw new Error('the app’s own error')
}

class Caught extends Component<{ report: (message: string) => void; children?: ReactNode }, { failed: boolean }> {
  override state = { failed: false }
  // NitroUI logs React's errorBoundary with each caught error. Give the console a
  // printable boundary instead of serializing the mounted Fiber tree four times.
  toJSON() {
    return { name: 'Caught', failed: this.state.failed }
  }
  static getDerivedStateFromError() {
    return { failed: true }
  }
  override componentDidCatch(error: unknown) {
    this.props.report(error instanceof Error ? error.message : String(error))
  }
  override render() {
    return this.state.failed ? null : this.props.children
  }
}

it('a component that renders a string inside a text is an error naming it; other errors pass as they are', async () => {
  const errors: Record<string, string> = {}
  const report = (name: string) => (message: string) => { errors[name] = message }
  let root: unknown
  await render(
    <View className="tr-col" ref={(r: unknown) => { root = r }}>
      <Caught report={report('string')}>
        <Text className="tr-p">a <Word /> b</Text>
      </Caught>
      <Caught report={report('space')}>
        <Text className="tr-p">a <Spaced /> b</Text>
      </Caught>
      <Caught report={report('nested')}>
        <Text className="tr-p">a <Text className="tr-b">b <Word /></Text></Text>
      </Caught>
      <Caught report={report('own')}>
        <Text className="tr-p">a <Broken /></Text>
      </Caught>
      <Text className="tr-p">still <Text className="tr-b">here</Text></Text>
    </View>,
  )
  await waitFor(() => expect(Object.keys(errors).length).toBe(4))
  expect(errors.string!.startsWith('<Word> inside a <Text> rendered a string.')).toBe(true)
  expect(errors.space!.startsWith('<Spaced> inside a <Text> rendered a string.')).toBe(true)
  expect(errors.nested!.startsWith('<Word> inside a <Text> rendered a string.')).toBe(true)
  expect(errors.own).toBe('the app’s own error')
  // The rest of the screen is untouched.
  const read = () => (JSON.parse(probe.read(root as never)) as NativeView).children as Label[]
  await waitFor(() => expect(read().length).toBe(1))
  expect(read()[0]!.text!.string).toBe('still here')
})

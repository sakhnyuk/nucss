// Page 4: selectors (css/04-selectors.css).
import { Text, View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Button, Buttons, Code, Label, Page, Section, Tap } from '../ui'

const range = (n: number) => Array.from({ length: n }, (_, i) => i + 1)

export function SelectorsPage() {
  const [marked, setMarked] = useState<number[]>([2, 4])
  const [ends, setEnds] = useState(3)
  const [flags, setFlags] = useState<boolean[]>([false, false, false])
  const [picked, setPicked] = useState(1)
  const [filled, setFilled] = useState(false)
  const toggleMark = (i: number) => setMarked((m) => (m.includes(i) ? m.filter((x) => x !== i) : [...m, i]))
  const toggleFlag = (i: number) => setFlags((f) => f.map((on, j) => (j === i ? !on : on)))
  return (
    <Page intro="Selectors from css/04-selectors.css. React only changes classes and children; CSS decides what moves.">
      <Section
        title=":nth-child(odd), :nth-child(3n), :first-child, :last-child"
        note="Odd rows are indented, every third row is taller, the first row is 64px shorter on the right, the last 128px."
      >
        <View className="sl-list">
          {range(9).map((i) => (
            <View key={String(i)} className="box fill-blue r-6">
              <Label>{`row ${i}`}</Label>
            </View>
          ))}
        </View>
      </Section>

      <Section
        title=":not(.marked) and :nth-child(2 of .marked)"
        note="Tap rows to mark them (red). Unmarked rows are narrower (:not); the second marked row, wherever it is, is indented (of S)."
      >
        <View className="sl-of">
          {range(6).map((i) => (
            <Tap
              key={String(i)}
              className={marked.includes(i) ? 'box marked fill-red r-6' : 'box fill-gray r-6'}
              onTap={() => toggleMark(i)}
            >
              <Label>{marked.includes(i) ? `${i}: marked` : String(i)}</Label>
            </Tap>
          ))}
        </View>
      </Section>

      <Section
        title=":first-child, :last-child, :only-child"
        note="flex-grow 2 for the first, 3 for the last, 1 between. With one item left, :only-child makes it half the width, centered."
      >
        <View className="sl-ends">
          {range(ends).map((i) => (
            <View key={String(i)} className="box fill-teal">
              <Label>{String(i)}</Label>
            </View>
          ))}
        </View>
        <Buttons>
          <Button title="Add" onTap={() => setEnds((n) => Math.min(5, n + 1))} />
          <Button title="Remove" onTap={() => setEnds((n) => Math.max(1, n - 1))} tone="gray" />
        </Buttons>
      </Section>

      <Section
        title=":has()"
        note="Tap a slot to flag it. .sl-card:has(.flag) gets taller padding; a flagged slot is taller; .sl-slot:has(+ .flag), the slot right before a flagged one, drops down (a 'previous sibling' selector)."
      >
        <Code>{'.sl-card:has(.flag)   .sl-slot:has(+ .flag)'}</Code>
        <View className="sl-card fill-softer">
          {flags.map((on, i) => (
            <Tap
              key={String(i)}
              className={on ? 'box sl-slot flag fill-orange r-6' : 'box sl-slot fill-blue r-6'}
              onTap={() => toggleFlag(i)}
            >
              <Label>{on ? 'flag' : 'tap'}</Label>
            </Tap>
          ))}
        </View>
      </Section>

      <Section
        title="Sibling combinators + and ~"
        note="Tap an item to pick it. .picked is tallest, .picked + * (the next one) is taller, .picked ~ * (every later one) drops 18px."
      >
        <View className="sl-sib">
          {range(5).map((i) => (
            <Tap
              key={String(i)}
              className={i === picked ? 'box picked fill-red r-6' : 'box fill-purple r-6'}
              onTap={() => setPicked(i)}
            >
              <Label>{String(i)}</Label>
            </Tap>
          ))}
        </View>
      </Section>

      <Section
        title=":empty"
        note="Two holders with padding: 12px. The left one always holds a box; the right one is :empty until you fill it, and an empty holder shrinks to padding: 3px."
      >
        <View className="sl-empties">
          <View className="sl-holder fill-soft">
            <View className="box fill-green r-6" />
          </View>
          <View className="sl-holder fill-soft">
            {filled ? <View className="box fill-green r-6" /> : null}
          </View>
        </View>
        <Button title={filled ? 'Empty the right one' : 'Fill the right one'} onTap={() => setFilled((f) => !f)} />
      </Section>

      <Section
        title="Type selectors: View, Text, *-of-type"
        note=".sl-types > View is 16px high; > Text is indented 24px, the first Text (:first-of-type) 64px; the last View (:last-of-type) is half wide. No classes on the children."
      >
        <View className="sl-types">
          <View className="fill-blue r-4" />
          <Text className="fs-13">Text one</Text>
          <View className="fill-blue r-4" />
          <Text className="fs-13">Text two</Text>
          <View className="fill-blue r-4" />
        </View>
      </Section>
    </Page>
  )
}

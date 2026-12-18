// Page 3: flexbox (css/03-flex.css).
import { Text, View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Button, Buttons, Code, Label, Page, Section, Tap } from '../ui'

const words = ['CSS', 'flex-wrap', 'gap', 'Taffy', 'NitroUI', 'cascade', 'iOS', 'layout', 'grid']

const justify = [
  ['fx-j-start', 'flex-start'],
  ['fx-j-center', 'center'],
  ['fx-j-end', 'flex-end'],
  ['fx-j-between', 'space-between'],
  ['fx-j-around', 'space-around'],
  ['fx-j-evenly', 'space-evenly'],
] as const

const aligns = [
  ['fx-a-start', 'flex-start'],
  ['fx-a-center', 'center'],
  ['fx-a-end', 'flex-end'],
  ['fx-a-stretch', 'stretch'],
] as const

const navItems = ['Logo', 'Home', 'Docs', 'Blog', 'Login']

export function FlexPage() {
  const [chips, setChips] = useState(5)
  const [reorder, setReorder] = useState(false)
  const [reverse, setReverse] = useState(false)
  const [push, setPush] = useState(4)
  return (
    <Page intro="Flexbox from CSS (css/03-flex.css). Boxes with a className start from CSS initial values; display: flex is declared.">
      <Section title="flex-wrap + gap" note="Chips wrap onto new lines; gap: 6px 8px spaces rows and columns. Add chips to watch them wrap.">
        <View className="fx-wrap">
          {words.slice(0, chips).map((w) => (
            <View key={w} className="fx-chip fill-blue r-14">
              <Text className="ink-white fs-14">
                {w}
              </Text>
            </View>
          ))}
        </View>
        <Buttons>
          <Button title="Add chip" onTap={() => setChips((c) => Math.min(words.length, c + 1))} />
          <Button title="Remove chip" onTap={() => setChips((c) => Math.max(1, c - 1))} tone="gray" />
        </Buttons>
      </Section>

      <Section title="flex-grow 1 : 2 : 3" note="From flex-basis: 0 the row is shared exactly 1 : 2 : 3.">
        <View className="fx-row fx-grow">
          <View className="box fx-g1 fill-teal">
            <Label>1</Label>
          </View>
          <View className="box fx-g2 fill-teal">
            <Label>2</Label>
          </View>
          <View className="box fx-g3 fill-teal">
            <Label>3</Label>
          </View>
        </View>
      </Section>

      <Section
        title="flex-shrink 0 : 1 : 2"
        note="Three items of flex-basis: 160px don't fit. shrink 0 keeps 160px; the others give up the overflow in proportion to shrink × basis."
      >
        <View className="fx-row fx-shrink">
          <View className="box fx-s0 fill-purple">
            <Label>shrink 0</Label>
          </View>
          <View className="box fx-s1 fill-purple">
            <Label>shrink 1</Label>
          </View>
          <View className="box fx-s2 fill-purple">
            <Label>shrink 2</Label>
          </View>
        </View>
      </Section>

      <Section title="justify-content" note="The same three 40px boxes, one row per value.">
        {justify.map(([cls, name]) => (
          <View key={cls}>
            <Code>{name}</Code>
            <View className={`fx-justify ${cls} fill-softer`}>
              <View className="box fill-blue r-6" />
              <View className="box fill-blue r-6" />
              <View className="box fill-blue r-6" />
            </View>
          </View>
        ))}
      </Section>

      <Section
        title="align-items, side by side"
        note="Bars of 20, 40 and 60px in an 84px row. stretch ignores their heights (a more specific rule sets height: auto)."
      >
        <View className="fx-aligns">
          {aligns.map(([cls, name]) => (
            <View key={cls} className="fx-align-cell">
              <View className={`fx-align ${cls} fill-softer`}>
                <View className="fx-bar fx-h1 fill-orange r-4" />
                <View className="fx-bar fx-h2 fill-orange r-4" />
                <View className="fx-bar fx-h3 fill-orange r-4" />
              </View>
              <Text className="fx-align-caption fs-11 ink-gray">
                {name}
              </Text>
            </View>
          ))}
        </View>
      </Section>

      <Section
        title="order and flex-direction"
        note="order: 9 should send the red box to the end and order: -1 bring the green one to the front. row-reverse flips the main axis."
      >
        <Code>{`${reorder ? ':first-child { order: 9 } :nth-child(3) { order: -1 }' : 'order: 0'}${reverse ? '; row-reverse' : ''}`}</Code>
        <View className={`fx-order${reorder ? ' reorder' : ''}${reverse ? ' reverse' : ''}`}>
          {[1, 2, 3, 4].map((i) => (
            <View key={String(i)} className={`box ${i === 1 ? 'fill-red' : i === 3 ? 'fill-green' : 'fill-blue'}`}>
              <Label>{String(i)}</Label>
            </View>
          ))}
        </View>
        <Buttons>
          <Button title={reorder ? 'order: 0' : 'Reorder'} onTap={() => setReorder((r) => !r)} />
          <Button title={reverse ? 'row' : 'row-reverse'} onTap={() => setReverse((r) => !r)} tone="gray" />
        </Buttons>
      </Section>

      <Section
        title="margin: auto"
        note="Tap a nav item: it gets margin-left: auto and pushes itself and everything after it to the right. Below, margin: auto on all sides centers a box."
      >
        <View className="fx-nav fill-softer">
          {navItems.map((name, i) => (
            <Tap
              key={name}
              className={i === push ? 'box push fill-red r-6' : 'box fill-blue r-6'}
              onTap={() => setPush(i)}
            >
              <Label>{name}</Label>
            </Tap>
          ))}
        </View>
        <View className="fx-center fill-softer">
          <View className="box fill-green">
            <Label>margin: auto</Label>
          </View>
        </View>
      </Section>

      <Section
        title="min-width: auto on a text"
        note="A 200px row: a text with flex: 1 and a 120px box. The text's automatic minimum is its widest word, so the row overflows rather than break the word. With min-width: 0 the text may shrink below it."
      >
        <View className="fx-words fill-softer">
          <Text className="fx-word">Incomprehensibilities everywhere</Text>
          <View className="fx-fixed fill-orange r-6" />
        </View>
        <Code>{'.fx-word { flex: 1 } (min-width: auto)'}</Code>
        <View className="fx-words fill-softer">
          <Text className="fx-word fx-shrink">Incomprehensibilities everywhere</Text>
          <View className="fx-fixed fill-orange r-6" />
        </View>
        <Code>{'.fx-word.fx-shrink { min-width: 0 }'}</Code>
      </Section>
    </Page>
  )
}

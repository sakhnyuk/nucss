// Page 5: the cascade (css/05-cascade.css). Each bar's width is the winning declaration; the thin line under it is drawn
// at the expected width with the layout prop, so a correct cascade makes the bar end exactly where the line ends.
import { View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Code, Label, Page, Section, Tap } from '../ui'

type Case = {
  title: string
  note: string
  rules: string
  base: string
  extra: string
  /** The expected width with the extra classes, and without. */
  on: number
  off: number
}

const cases: Case[] = [
  {
    title: '1. Specificity',
    note: 'Two classes beat one, even when the one-class rule comes later. Tap the bar to toggle .cs-spec2.',
    rules: '.cs-spec.cs-spec2 { width: 200px }\n.cs-spec { width: 90px }',
    base: 'cs-spec',
    extra: 'cs-spec2',
    on: 200,
    off: 90,
  },
  {
    title: '2. Source order',
    note: 'Same specificity: the later rule wins. Tap to toggle .cs-order2.',
    rules: '.cs-order { width: 90px }\n.cs-order.cs-order2 { width: 120px }\n.cs-order.cs-order2 { width: 170px }',
    base: 'cs-order',
    extra: 'cs-order2',
    on: 170,
    off: 90,
  },
  {
    title: '3. @layer order',
    note: 'A later layer wins whatever the specificity: the three-class rule in cs-low loses either way. Tap: nothing changes.',
    rules: '@layer cs-low, cs-high;\n@layer cs-high { .cs-layer { width: 130px } }\n@layer cs-low { .cs-layer.cs-layer2.cs-layer3 { width: 280px } }',
    base: 'cs-layer',
    extra: 'cs-layer2 cs-layer3',
    on: 130,
    off: 130,
  },
  {
    title: '4. Unlayered beats layered',
    note: 'Styles outside any @layer beat every layer. Tap: nothing changes.',
    rules: '@layer cs-high { .cs-unl.cs-unl2 { width: 280px } }\n.cs-unl { width: 150px }',
    base: 'cs-unl',
    extra: 'cs-unl2',
    on: 150,
    off: 150,
  },
  {
    title: '5. !important flips the layers',
    note: '!important beats the more specific normal rule, and among important declarations the EARLIER layer wins.',
    rules: '@layer cs-low { .cs-imp { width: 60px !important } }\n@layer cs-high { .cs-imp { width: 180px !important } }\n.cs-imp.cs-imp2 { width: 280px }',
    base: 'cs-imp',
    extra: 'cs-imp2',
    on: 60,
    off: 60,
  },
  {
    title: '6. :where() has zero specificity',
    note: 'One plain class beats a two-class selector inside :where(), even placed before it.',
    rules: '.cs-where { width: 110px }\n:where(.cs-where.cs-where2) { width: 280px }',
    base: 'cs-where',
    extra: 'cs-where2',
    on: 110,
    off: 110,
  },
  {
    title: '7. :is() takes its most specific argument',
    note: ':is(.cs-is, .cs-x.cs-y.cs-z) counts as three classes, so it beats the later two-class rule.',
    rules: ':is(.cs-is, .cs-x.cs-y.cs-z) { width: 220px }\n.cs-is.cs-is2 { width: 100px }',
    base: 'cs-is',
    extra: 'cs-is2',
    on: 220,
    off: 220,
  },
]

function Bar({ c }: { c: Case }) {
  const [on, setOn] = useState(true)
  const expected = on ? c.on : c.off
  return (
    <Section title={c.title} note={c.note}>
      <Code>{c.rules}</Code>
      <Tap
        className={on ? `cs-bar ${c.base} ${c.extra} fill-blue r-4` : `cs-bar ${c.base} fill-blue r-4`}
        onTap={() => setOn((o) => !o)}
      />
      <View className="cs-ruler fill-red r-2" layout={{ width: expected }} />
      <Code>{`className="${on ? `${c.base} ${c.extra}` : c.base}" → expected ${expected}px`}</Code>
    </Section>
  )
}

function InlineCase() {
  const [inline, setInline] = useState(true)
  const expected = inline ? 90 : 280
  return (
    <Section
      title="8. The layout prop is the inline style"
      note={'layout={{ width: 90 }} beats a three-class rule, as style="…" does on the web. Tap to remove the prop.'}
    >
      <Code>{'.cs-inline.cs-inline.cs-inline { width: 280px }'}</Code>
      <Tap
        className="cs-bar cs-inline fill-blue r-4"
        layout={inline ? { width: 90 } : {}}
        onTap={() => setInline((i) => !i)}
      >
        <Label>{inline ? 'layout' : 'CSS'}</Label>
      </Tap>
      <View className="cs-ruler fill-red r-2" layout={{ width: expected }} />
      <Code>{`${inline ? 'layout={{ width: 90 }}' : 'no layout prop'} → expected ${expected}px`}</Code>
    </Section>
  )
}

function VarsCase() {
  const [on, setOn] = useState(true)
  return (
    <Section
      title="9–10. Custom properties inherit; @property can stop that"
      note="The parent sets --cs-w: 180px and --cs-local: 240px. The child and the grandchild (through a plain View) read var(--cs-w, 40px). --cs-local is registered with inherits: false, so its readers get the initial 30px. Tap to toggle .cs-vars on the parent: the first two fall back to 40px."
    >
      <Code>{'.cs-vars { --cs-w: 180px; --cs-local: 240px }\n@property --cs-local { inherits: false; initial-value: 30px }'}</Code>
      <Tap className={`${on ? 'cs-parent cs-vars' : 'cs-parent'} fill-softer`} onTap={() => setOn((o) => !o)}>
        <View className="cs-bar cs-from-var fill-teal r-4">
          <Label>child</Label>
        </View>
        <View className="cs-ruler fill-red r-2" layout={{ width: on ? 180 : 40 }} />
        <View>
          <View className="cs-bar cs-from-var fill-teal r-4">
            <Label>grandchild</Label>
          </View>
          <View className="cs-ruler fill-red r-2" layout={{ width: on ? 180 : 40 }} />
        </View>
        <View className="cs-bar cs-from-local fill-purple r-4">
          <Label>local</Label>
        </View>
        <View className="cs-ruler fill-red r-2" layout={{ width: 30 }} />
      </Tap>
    </Section>
  )
}

export function CascadePage() {
  return (
    <Page intro="The cascade from css/05-cascade.css. Each blue bar sets width in several competing rules; the red line under it is the width the CSS cascade says should win.">
      {cases.map((c) => (
        <Bar key={c.base} c={c} />
      ))}
      <InlineCase />
      <VarsCase />
    </Page>
  )
}

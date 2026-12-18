import { View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Chips, Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { Grow } from './flex/Grow'
import growCode from './flex/Grow.tsx?source'
import { Row } from './flex/Row'
import rowCode from './flex/Row.tsx?source'
import { Wrap } from './flex/Wrap'
import wrapCode from './flex/Wrap.tsx?source'
import { Tile } from './Tile'

const justify = ['justify-start', 'justify-center', 'justify-end', 'justify-between', 'justify-around', 'justify-evenly'] as const
const align = ['items-start', 'items-center', 'items-end', 'items-stretch'] as const

export function FlexPage() {
  const [j, setJ] = useState<(typeof justify)[number]>('justify-between')
  const [a, setA] = useState<(typeof align)[number]>('items-center')
  return (
    <Screen>
      <Lead>Flexbox lays children out in a row or a column, as on the web: display: flex with CSS's initial values (a row, items stretched), not React Native's column.</Lead>
      <Support ios="yes" android="yes" />
      <Section title="A row">
        <Example code={rowCode}>
          <Row />
        </Example>
      </Section>
      <Section title="Growing">
        <Example description="grow takes the free space: the middle tile fills what the others leave." code={growCode}>
          <Grow />
        </Example>
      </Section>
      <Section title="Wrapping">
        <Example code={wrapCode}>
          <Wrap />
        </Example>
      </Section>
      <Section title="Justify and align">
        <Example
          description="Pick a value: the classes below change with it."
          code={`<View className="flex h-36 flex-row ${j} ${a} gap-2">\n  <Tile className="h-10">01</Tile>\n  <Tile className="h-16">02</Tile>\n  <Tile>03</Tile>\n</View>`}
          controls={
            <>
              <Chips label="justify-content" options={justify} value={j} onChange={setJ} />
              <Chips label="align-items" options={align} value={a} onChange={setA} />
            </>
          }
        >
          <View className={`flex h-36 flex-row ${j} ${a} gap-2 rounded-lg bg-muted`}>
            <Tile className="h-10">01</Tile>
            <Tile className="h-16">02</Tile>
            <Tile>03</Tile>
          </View>
        </Example>
      </Section>
    </Screen>
  )
}

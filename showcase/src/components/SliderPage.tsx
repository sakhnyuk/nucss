import { ApiTable, Code, Example, Gap, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import kitSource from '../kit/slider.tsx?source'
import { SliderDemo } from './stateful/SliderDemo'
import exampleCode from './stateful/SliderDemo.tsx?source'

export function SliderPage() {
  return (
    <Screen>
      <Lead>{'Drag to pick a value in a range: the pan gesture of NitroUI over the track.'}</Lead>
      <Support ios="yes" android="yes" />
      <Example code={exampleCode}>
        <SliderDemo />
      </Example>
      
      <Gap>{"A tap on the track doesn't move the thumb: NitroUI's gesture recognizers report no touch location."}</Gap>
      <Section title="API">
        <ApiTable rows={[['value / defaultValue', 'number', '50'], ['min / max / step', 'number', '0 / 100 / 1']]} />
      </Section>
      <Section title="Source">
        <Code>{kitSource}</Code>
      </Section>
    </Screen>
  )
}

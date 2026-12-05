import { ApiTable, Code, Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import kitSource from '../kit/checkbox.tsx?source'
import { RadioDemo } from './stateful/RadioDemo'
import exampleCode from './stateful/RadioDemo.tsx?source'

export function RadioGroupPage() {
  return (
    <Screen>
      <Lead>{'A set of checkable buttons, of which no more than one can be checked at a time.'}</Lead>
      <Support ios="yes" android="yes" />
      <Example code={exampleCode}>
        <RadioDemo />
      </Example>

      <Section title="API">
        <ApiTable rows={[['value / defaultValue', 'string', ''], ['onValueChange', '(value) => void', ''], ['RadioGroupItem value', 'string', '']]} />
      </Section>
      <Section title="Source">
        <Code>{kitSource}</Code>
      </Section>
    </Screen>
  )
}

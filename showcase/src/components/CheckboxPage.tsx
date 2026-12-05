import { ApiTable, Code, Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import kitSource from '../kit/checkbox.tsx?source'
import { CheckboxDemo } from './stateful/CheckboxDemo'
import exampleCode from './stateful/CheckboxDemo.tsx?source'

export function CheckboxPage() {
  return (
    <Screen>
      <Lead>{'A control that allows the user to toggle between checked and not checked.'}</Lead>
      <Support ios="yes" android="yes" />
      <Example code={exampleCode}>
        <CheckboxDemo />
      </Example>

      <Section title="API">
        <ApiTable rows={[['checked / defaultChecked', 'boolean', 'false'], ['onCheckedChange', '(checked) => void', ''], ['invalid', 'boolean', 'false']]} />
      </Section>
      <Section title="Source">
        <Code>{kitSource}</Code>
      </Section>
    </Screen>
  )
}

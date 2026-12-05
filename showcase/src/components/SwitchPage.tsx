import { ApiTable, Code, Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import kitSource from '../kit/switch.tsx?source'
import { SwitchDemo } from './stateful/SwitchDemo'
import exampleCode from './stateful/SwitchDemo.tsx?source'

export function SwitchPage() {
  return (
    <Screen>
      <Lead>{'A control that toggles between on and off.'}</Lead>
      <Support ios="yes" android="yes" />
      <Example code={exampleCode}>
        <SwitchDemo />
      </Example>

      <Section title="API">
        <ApiTable rows={[['checked / defaultChecked', 'boolean', 'false'], ['onCheckedChange', '(checked) => void', ''], ['disabled', 'boolean', 'false']]} />
      </Section>
      <Section title="Source">
        <Code>{kitSource}</Code>
      </Section>
    </Screen>
  )
}

import { ApiTable, Code, Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import kitSource from '../kit/toggle.tsx?source'
import { ToggleDemo } from './stateful/ToggleDemo'
import exampleCode from './stateful/ToggleDemo.tsx?source'

export function TogglePage() {
  return (
    <Screen>
      <Lead>{'A two-state button that can be on or off, alone or in a group.'}</Lead>
      <Support ios="yes" android="yes" />
      <Example code={exampleCode}>
        <ToggleDemo />
      </Example>

      <Section title="API">
        <ApiTable rows={[['pressed / defaultPressed', 'boolean', 'false'], ['variant', 'default | outline', 'default'], ['ToggleGroup type', 'single | multiple', '']]} />
      </Section>
      <Section title="Source">
        <Code>{kitSource}</Code>
      </Section>
    </Screen>
  )
}

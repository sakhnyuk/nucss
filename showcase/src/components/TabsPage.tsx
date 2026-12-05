import { ApiTable, Code, Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import kitSource from '../kit/tabs.tsx?source'
import { TabsDemo } from './stateful/TabsDemo'
import exampleCode from './stateful/TabsDemo.tsx?source'

export function TabsPage() {
  return (
    <Screen>
      <Lead>{'Layered sections of content, one shown at a time.'}</Lead>
      <Support ios="yes" android="yes" />
      <Example code={exampleCode}>
        <TabsDemo />
      </Example>

      <Section title="API">
        <ApiTable rows={[['value / defaultValue', 'string', ''], ['TabsTrigger value', 'string', ''], ['TabsContent value', 'string', '']]} />
      </Section>
      <Section title="Source">
        <Code>{kitSource}</Code>
      </Section>
    </Screen>
  )
}

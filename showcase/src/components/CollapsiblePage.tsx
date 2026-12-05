import { ApiTable, Code, Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import kitSource from '../kit/accordion.tsx?source'
import { CollapsibleDemo } from './stateful/CollapsibleDemo'
import exampleCode from './stateful/CollapsibleDemo.tsx?source'

export function CollapsiblePage() {
  return (
    <Screen>
      <Lead>{'A panel that expands and collapses.'}</Lead>
      <Support ios="yes" android="yes" />
      <Example code={exampleCode}>
        <CollapsibleDemo />
      </Example>

      <Section title="API">
        <ApiTable rows={[['open / defaultOpen', 'boolean', 'false'], ['onOpenChange', '(open) => void', '']]} />
      </Section>
      <Section title="Source">
        <Code>{kitSource}</Code>
      </Section>
    </Screen>
  )
}

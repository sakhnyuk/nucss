import { ApiTable, Code, Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import kitSource from '../kit/separator.tsx?source'
import { Separators } from './misc/Separators'
import exampleCode from './misc/Separators.tsx?source'

export function SeparatorPage() {
  return (
    <Screen>
      <Lead>Visually or semantically separates content.</Lead>
      <Support ios="yes" android="yes" />
      <Example code={exampleCode}>
        <Separators />
      </Example>
      
      <Section title="API">
        <ApiTable rows={[['orientation', 'horizontal | vertical', 'horizontal']]} />
      </Section>
      <Section title="Source">
        <Code>{kitSource}</Code>
      </Section>
    </Screen>
  )
}

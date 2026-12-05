import { ApiTable, Code, Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import kitSource from '../kit/accordion.tsx?source'
import { AccordionDemo } from './stateful/AccordionDemo'
import exampleCode from './stateful/AccordionDemo.tsx?source'

export function AccordionPage() {
  return (
    <Screen>
      <Lead>{'A stack of headings that each reveal a section of content.'}</Lead>
      <Support ios="yes" android="yes" />
      <Example code={exampleCode}>
        <AccordionDemo />
      </Example>

      <Section title="API">
        <ApiTable rows={[['type', 'single | multiple', ''], ['collapsible', 'boolean', 'true'], ['defaultValue', 'string[]', '[]']]} />
      </Section>
      <Section title="Source">
        <Code>{kitSource}</Code>
      </Section>
    </Screen>
  )
}

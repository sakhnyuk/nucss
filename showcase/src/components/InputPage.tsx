import { ApiTable, Code, Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import kitSource from '../kit/input.tsx?source'
import { Fields } from './form/Fields'
import exampleCode from './form/Fields.tsx?source'

export function InputPage() {
  return (
    <Screen>
      <Lead>A text field and a multi-line one, with their labels: the field's own border and radius, a muted placeholder (placeholder:text-muted-foreground). Focus shows a ring (focus-visible:ring-[3px], a box shadow).</Lead>
      <Support ios="yes" android="yes" />
      <Example code={exampleCode}>
        <Fields />
      </Example>
      <Section title="API">
        <ApiTable rows={[['Input', 'TextInput props', ''], ['Textarea', 'TextInput props, multiline', ''], ['Label', 'Text props', '']]} />
      </Section>
      <Section title="Source">
        <Code>{kitSource}</Code>
      </Section>
    </Screen>
  )
}

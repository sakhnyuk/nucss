import { ApiTable, Code, Example, Gap, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import kitSource from '../kit/progress.tsx?source'
import { ProgressDemo } from './misc/ProgressDemo'
import exampleCode from './misc/ProgressDemo.tsx?source'

export function ProgressPage() {
  return (
    <Screen>
      <Lead>Displays an indicator showing the completion progress of a task.</Lead>
      <Support ios="yes" android="yes" />
      <Example code={exampleCode}>
        <ProgressDemo />
      </Example>
      <Gap>The indicator's width is set inline (layout), and transitions of inline values are not done: shadcn's transition-all doesn't play.</Gap>
      <Section title="API">
        <ApiTable rows={[['value', 'number (0–100)', '0']]} />
      </Section>
      <Section title="Source">
        <Code>{kitSource}</Code>
      </Section>
    </Screen>
  )
}

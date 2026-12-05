import { ApiTable, Code, Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import kitSource from '../kit/alert.tsx?source'
import { Alerts } from './misc/Alerts'
import exampleCode from './misc/Alerts.tsx?source'

export function AlertPage() {
  return (
    <Screen>
      <Lead>{'Displays a callout for user attention. Its grid gets an icon column through :has() (has-[>.kit-icon]:grid-cols-[…]).'}</Lead>
      <Support ios="yes" android="yes" />
      <Example code={exampleCode}>
        <Alerts />
      </Example>
      
      <Section title="API">
        <ApiTable rows={[['variant', 'default | destructive', 'default']]} />
      </Section>
      <Section title="Source">
        <Code>{kitSource}</Code>
      </Section>
    </Screen>
  )
}

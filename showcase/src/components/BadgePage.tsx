import { ApiTable, Code, Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import kitSource from '../kit/badge.tsx?source'
import { Badges } from './badge/Badges'
import exampleCode from './badge/Badges.tsx?source'

export function BadgePage() {
  return (
    <Screen>
      <Lead>Displays a badge or a component that looks like a badge.</Lead>
      <Support ios="yes" android="yes" />
      <Example code={exampleCode}>
        <Badges />
      </Example>
      
      <Section title="API">
        <ApiTable rows={[['variant', 'default | secondary | destructive | outline', 'default']]} />
      </Section>
      <Section title="Source">
        <Code>{kitSource}</Code>
      </Section>
    </Screen>
  )
}

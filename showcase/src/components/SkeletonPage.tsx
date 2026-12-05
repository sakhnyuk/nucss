import { ApiTable, Code, Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import kitSource from '../kit/skeleton.tsx?source'
import { Skeletons } from './misc/Skeletons'
import exampleCode from './misc/Skeletons.tsx?source'

export function SkeletonPage() {
  return (
    <Screen>
      <Lead>Use to show a placeholder while content is loading: animate-pulse, a CSS @keyframes animation.</Lead>
      <Support ios="yes" android="yes" />
      <Example code={exampleCode}>
        <Skeletons />
      </Example>
      
      <Section title="API">
        <ApiTable rows={[['className', 'string', '']]} />
      </Section>
      <Section title="Source">
        <Code>{kitSource}</Code>
      </Section>
    </Screen>
  )
}

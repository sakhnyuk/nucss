import { ApiTable, Code, Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import kitSource from '../kit/avatar.tsx?source'
import { Avatars } from './misc/Avatars'
import exampleCode from './misc/Avatars.tsx?source'

export function AvatarPage() {
  return (
    <Screen>
      <Lead>An image element with a fallback for representing the user.</Lead>
      <Support ios="yes" android="yes" />
      <Example code={exampleCode}>
        <Avatars />
      </Example>
      <Section title="API">
        <ApiTable rows={[['image', 'ImageLoader', ''], ['fallback', 'string', '']]} />
      </Section>
      <Section title="Source">
        <Code>{kitSource}</Code>
      </Section>
    </Screen>
  )
}

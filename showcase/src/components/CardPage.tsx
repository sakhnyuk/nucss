import { ApiTable, Code, Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import kitSource from '../kit/card.tsx?source'
import { Login } from './card/Login'
import exampleCode from './card/Login.tsx?source'

export function CardPage() {
  return (
    <Screen>
      <Lead>Displays a card with header, content and footer.</Lead>
      <Support ios="yes" android="yes" />
      <Example code={exampleCode}>
        <Login />
      </Example>
      
      <Section title="API">
        <ApiTable rows={[['Card', 'the box', ''], ['CardHeader / CardTitle / CardDescription', 'the heading', ''], ['CardContent / CardFooter', 'the body, the actions', '']]} />
      </Section>
      <Section title="Source">
        <Code>{kitSource}</Code>
      </Section>
    </Screen>
  )
}

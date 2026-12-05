import { ApiTable, Code, Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import kitSource from '../kit/icon.tsx?source'
import iconsCss from '../kit/icons.css?source'
import { Icons } from './misc/Icons'
import exampleCode from './misc/Icons.tsx?source'

export function IconPage() {
  return (
    <Screen>
      <Lead>One-color icons (Lucide) in the color of their text: a box painted bg-current through the icon's SVG as a mask, as an inline SVG with currentColor is on the web. text-* colors one, size-* sizes it, animate-spin turns one.</Lead>
      <Support ios="yes" android="yes" />
      <Example code={exampleCode}>
        <Icons />
      </Example>
      <Section title="API">
        <ApiTable rows={[['name', "an icon of icons.css ('check', 'x', …)", ''], ['className', 'string: size-*, text-*', 'size-4, the text color']]} />
      </Section>
      <Section title="Source">
        <Code>{`${kitSource}\n\n${iconsCss}`}</Code>
      </Section>
    </Screen>
  )
}

import { Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { Inline } from './text/Inline'
import InlineCode from './text/Inline.tsx?source'
import { Links } from './text/Links'
import LinksCode from './text/Links.tsx?source'
import { Targets } from './text/Targets'
import TargetsCode from './text/Targets.tsx?source'
import { Components } from './text/Components'
import ComponentsCode from './text/Components.tsx?source'
import { Nested } from './text/Nested'
import NestedCode from './text/Nested.tsx?source'
import { Selectors } from './text/Selectors'
import SelectorsCode from './text/Selectors.tsx?source'

export function TextPage() {
  return (
    <Screen>
      <Lead>{'A Text inside a Text is a part of the same paragraph, styled by CSS as an inline element: one native label, native line breaking.'}</Lead>
      <Support ios="yes" android="yes" note={'A nested text takes text styles (color, font, weight, style, spacing, decoration, background, opacity), not a box: padding, margin and border do nothing on it. Only text goes inside a Text.'} />
      <Section title="Styled parts">
        <Example code={InlineCode}>
          <Inline />
        </Example>
        <Example code={NestedCode} description={'Any depth: an inner text inherits from the one around it.'}>
          <Nested />
        </Example>
      </Section>
      <Section title="Links">
        <Example code={LinksCode} description={'onPress on a nested text; active: styles it while the touch is down.'}>
          <Links />
        </Example>
        <Example code={TargetsCode} description={'The innermost handler under the finger gets the press. On Android a tap recognizer of a view around the text fires too (NitroUI chooses no winner there yet).'}>
          <Targets />
        </Example>
      </Section>
      <Section title="Through components">
        <Example code={ComponentsCode} description={'A nested text may be rendered by any component, or by several.'}>
          <Components />
        </Example>
      </Section>
      <Section title="Selectors">
        <Example code={SelectorsCode} description={'Nested texts are elements for selectors: children, :first-child, attributes.'}>
          <Selectors />
        </Example>
      </Section>
    </Screen>
  )
}

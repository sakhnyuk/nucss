import { Example, Lead, P, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { Sizes } from './type/Sizes'
import SizesCode from './type/Sizes.tsx?source'
import { Inherit } from './type/Inherit'
import InheritCode from './type/Inherit.tsx?source'
import { Lines } from './type/Lines'
import LinesCode from './type/Lines.tsx?source'
import { Decoration } from './type/Decoration'
import DecorationCode from './type/Decoration.tsx?source'
import { Roles } from './type/Roles'
import RolesCode from './type/Roles.tsx?source'

export function TypographyPage() {
  return (
    <Screen>
      <Lead>{"Text styles on a Text with a class, or inherited from its views as CSS inherits them: size, weight, style, line height, letter spacing, alignment, decoration, case, and the platform's text roles."}</Lead>
      <Support ios="yes" android="yes" />
      <Section title="Size and weight">
        <Example code={SizesCode}>
          <Sizes />
        </Example>
      </Section>
      <Section title="Inheritance">
        <Example code={InheritCode} description={"The view's text classes reach every Text inside it, as on the web."}>
          <Inherit />
        </Example>
      </Section>
      <Section title="Lines, spacing, alignment">
        <Example code={LinesCode}>
          <Lines />
        </Example>
      </Section>
      <Section title="Decoration">
        <Example code={DecorationCode}>
          <Decoration />
        </Example>
      </Section>
      <Section title="Platform text roles">
        <P>{"@nucss/tailwind's theme adds the platform's text styles (Dynamic Type on iOS, Material's type scale on Android): they follow the user's text size."}</P>
        <Example code={RolesCode}>
          <Roles />
        </Example>
      </Section>
    </Screen>
  )
}

import { Example, Lead, P, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { Palette } from './color/Palette'
import PaletteCode from './color/Palette.tsx?source'
import { Functions } from './color/Functions'
import FunctionsCode from './color/Functions.tsx?source'
import FunctionsCss from './color/functions.css?source'
import { Roles } from './color/Roles'
import RolesCode from './color/Roles.tsx?source'
import RolesCss from './color/roles.css?source'

export function ColorPage() {
  return (
    <Screen>
      <Lead>{"Colors as CSS has them: Tailwind's oklch palette, opacity modifiers, color-mix(), custom properties, light-dark(), and the platform's own colors as roles and CSS system colors."}</Lead>
      <Support ios="yes" android="yes" />
      <Section title="Palette and opacity">
        <Example code={PaletteCode}>
          <Palette />
        </Example>
      </Section>
      <Section title="Color functions">
        <P>{"color-mix(), oklch() and light-dark() as plain CSS."}</P>
        <Example code={`${FunctionsCss}\n\n${FunctionsCode}`}>
          <Functions />
        </Example>
      </Section>
      <Section title="Platform colors">
        <P>{"Roles are the platform's colors (UIKit's on iOS, Material 3 and dynamic colors on Android): Tailwind classes from @nucss/tailwind, and CSS's system colors."}</P>
        <Example code={`${RolesCss}\n\n${RolesCode}`}>
          <Roles />
        </Example>
      </Section>
    </Screen>
  )
}

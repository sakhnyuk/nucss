import { Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { Breakpoints } from './media/Breakpoints'
import BreakpointsCode from './media/Breakpoints.tsx?source'
import { Container } from './media/Container'
import ContainerCode from './media/Container.tsx?source'
import { Settings } from './media/Settings'
import SettingsCode from './media/Settings.tsx?source'

export function MediaPage() {
  return (
    <Screen>
      <Lead>{"Media queries read the window (width, orientation), the user's settings (color scheme, reduced motion) and the platform; container queries read a box's own size."}</Lead>
      <Support ios="yes" android="yes" />
      <Section title="Breakpoints">
        <Example code={BreakpointsCode} description={"sm: is 40rem (640 pt): on a phone in portrait it does not apply; turn the phone or use a tablet."}>
          <Breakpoints />
        </Example>
      </Section>
      <Section title="Container queries">
        <Example code={ContainerCode} description={"@container on the box, @3xs: (16rem) and @2xs: (18rem) on its children: they read the box's content width, its border and padding taken off. Pick a width."}>
          <Container />
        </Example>
      </Section>
      <Section title="User settings">
        <Example code={SettingsCode}>
          <Settings />
        </Example>
      </Section>
    </Screen>
  )
}

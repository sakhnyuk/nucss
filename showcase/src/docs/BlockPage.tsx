import { Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { Stack } from './block/Stack'
import StackCode from './block/Stack.tsx?source'
import { Absolute } from './block/Absolute'
import AbsoluteCode from './block/Absolute.tsx?source'
import { Hidden } from './block/Hidden'
import HiddenCode from './block/Hidden.tsx?source'

export function BlockPage() {
  return (
    <Screen>
      <Lead>{"A view with a class starts from CSS's initial values: display: block. Its children stack one under the other and take the full width, margins and padding apply as on the web; position: relative and absolute place a box against its containing block."}</Lead>
      <Support ios="yes" android="yes" />
      <Section title="Block flow">
        <Example code={StackCode} description={"Blocks stack and fill the width; a fixed width keeps its own."}>
          <Stack />
        </Example>
      </Section>
      <Section title="Positioning">
        <Example code={AbsoluteCode} description={"An absolute box is placed by its insets against the nearest positioned ancestor (relative)."}>
          <Absolute />
        </Example>
      </Section>
      <Section title="Showing and hiding">
        <Example code={HiddenCode} title="display: none" description={"hidden takes the box out of layout; the others close up."}>
          <Hidden />
        </Example>
      </Section>
    </Screen>
  )
}

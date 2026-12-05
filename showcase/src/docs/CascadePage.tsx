import { Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { Layers } from './cascade/Layers'
import LayersCode from './cascade/Layers.tsx?source'
import LayersCss from './cascade/layers.css?source'
import { Inline } from './cascade/Inline'
import InlineCode from './cascade/Inline.tsx?source'

export function CascadePage() {
  return (
    <Screen>
      <Lead>{"The cascade as CSS has it: specificity, order, layers and !important; inheritance; and the inline layout and style props, which beat every rule as an inline style does."}</Lead>
      <Support ios="yes" android="yes" />
      <Section title="Layers and specificity">
        <Example code={`${LayersCss}\n\n${LayersCode}`} description={"An unlayered rule beats every layer; within layers the later one wins; !important reverses the layer order."}>
          <Layers />
        </Example>
      </Section>
      <Section title="Inline beats rules">
        <Example code={InlineCode} description={"layout={{ width: 120 }} beats w-full: the layout prop is the inline style."}>
          <Inline />
        </Example>
      </Section>
    </Screen>
  )
}

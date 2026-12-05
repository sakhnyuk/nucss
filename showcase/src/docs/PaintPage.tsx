import { Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { Borders } from './paint/Borders'
import BordersCode from './paint/Borders.tsx?source'
import { Shadows } from './paint/Shadows'
import ShadowsCode from './paint/Shadows.tsx?source'
import { Gradients } from './paint/Gradients'
import GradientsCode from './paint/Gradients.tsx?source'
import { Opacity } from './paint/Opacity'
import OpacityCode from './paint/Opacity.tsx?source'

export function PaintPage() {
  return (
    <Screen>
      <Lead>{"Borders of every style per side, radii, outlines, shadows and rings, and gradients: painted by nucss on the native view."}</Lead>
      <Support ios="yes" android="yes" />
      <Section title="Radii and borders">
        <Example code={BordersCode}>
          <Borders />
        </Example>
      </Section>
      <Section title="Shadows, rings, outlines">
        <Example code={ShadowsCode} previewClassName="p-2">
          <Shadows />
        </Example>
      </Section>
      <Section title="Gradients">
        <Example code={GradientsCode}>
          <Gradients />
        </Example>
      </Section>
      <Section title="Opacity">
        <Example code={OpacityCode}>
          <Opacity />
        </Example>
      </Section>
    </Screen>
  )
}

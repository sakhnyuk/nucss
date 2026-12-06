import { Example, Lead, P, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { Borders } from './paint/Borders'
import BordersCode from './paint/Borders.tsx?source'
import { Shadows } from './paint/Shadows'
import ShadowsCode from './paint/Shadows.tsx?source'
import { Gradients } from './paint/Gradients'
import GradientsCode from './paint/Gradients.tsx?source'
import { Repeating } from './paint/Repeating'
import RepeatingCode from './paint/Repeating.tsx?source'
import RepeatingCss from './paint/repeating.css?source'
import { Periods } from './paint/Periods'
import PeriodsCode from './paint/Periods.tsx?source'
import PeriodsCss from './paint/periods.css?source'
import { Lines } from './paint/Lines'
import LinesCode from './paint/Lines.tsx?source'
import LinesCss from './paint/lines.css?source'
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
      <Section title="Repeating gradients">
        <P>{"repeating-linear-gradient(), repeating-radial-gradient() and repeating-conic-gradient() repeat the stops' span to the box's edges. Hard stops (two stops at one position) draw hard edges in every period, however many periods the box holds."}</P>
        <Example code={`${RepeatingCss}\n\n${RepeatingCode}`} title="Stripes, rings, rays" description={"Stripes at -45deg every 16px, a ring every 12px out from the middle, a ray every 30deg around it."}>
          <Repeating />
        </Example>
        <Example code={`${PeriodsCss}\n\n${PeriodsCode}`} title="Many thin periods" description={"A dial of 120 ticks half a degree wide; red lines 1px wide and 1px apart; graph paper of two crossed repeating gradients."}>
          <Periods />
        </Example>
        <Example code={`${LinesCss}\n\n${LinesCode}`} title="A tall box" description={"A 1px line every 64px down 960px: fifteen lines, the first at the top edge, each as thin as the others."}>
          <Lines />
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

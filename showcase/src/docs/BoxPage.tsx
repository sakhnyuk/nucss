import { Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { Sizing } from './box/Sizing'
import SizingCode from './box/Sizing.tsx?source'
import { Fractions } from './box/Fractions'
import FractionsCode from './box/Fractions.tsx?source'
import { Units } from './box/Units'
import UnitsCode from './box/Units.tsx?source'
import { Margins } from './box/Margins'
import MarginsCode from './box/Margins.tsx?source'
import { SafeArea } from './box/SafeArea'
import SafeAreaCode from './box/SafeArea.tsx?source'

export function BoxPage() {
  return (
    <Screen>
      <Lead>{"Sizes, padding, margins and borders, with CSS units: percentages, rem, viewport units and math (calc(), min(), max(), clamp())."}</Lead>
      <Support ios="yes" android="yes" />
      <Section title="Box sizing">
        <Example code={SizingCode} description={"Width 160 pt, padding 16, border 4: border-box keeps 160, content-box adds them (192)."}>
          <Sizing />
        </Example>
      </Section>
      <Section title="Fractions and aspect ratio">
        <Example code={FractionsCode}>
          <Fractions />
        </Example>
      </Section>
      <Section title="Units and math">
        <Example code={UnitsCode} description={"20vw, calc(100% - 3rem), clamp(): the window and the text size feed them."}>
          <Units />
        </Example>
      </Section>
      <Section title="Margins">
        <Example code={MarginsCode} description={"Vertical margins of blocks collapse, as on the web: 24 between, not 16 + 24."}>
          <Margins />
        </Example>
      </Section>
      <Section title="Safe area">
        <Example code={SafeAreaCode} description={"env(safe-area-inset-*) is the screen's inset under the status bar, the notch and the home indicator, as in a web page with viewport-fit=cover: pad a fixed bar or a sheet's edge with it."}>
          <SafeArea />
        </Example>
      </Section>
    </Screen>
  )
}

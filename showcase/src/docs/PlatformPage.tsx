import { Example, Lead, P, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { Variants } from './platform/Variants'
import VariantsCode from './platform/Variants.tsx?source'
import { InCss } from './platform/InCss'
import { NativeSheetButton } from './platform/NativeSheet'
import InCssCode from './platform/InCss.tsx?source'
import InCssCss from './platform/platform.css?source'

export function PlatformPage() {
  return (
    <Screen>
      <Lead>{"ios: and android: are Tailwind variants over a media feature of nucss, @media (platform: ios). One stylesheet for both, each platform takes its rules."}</Lead>
      <Support ios="yes" android="yes" />
      <Section title="Variants">
        <Example code={VariantsCode}>
          <Variants />
        </Example>
      </Section>
      <Section title="In CSS">
        <Example code={`${InCssCss}\n\n${InCssCode}`}>
          <InCss />
        </Example>
      </Section>
      <Section title="In the platform's sheet">
        <P>{"NitroUI's native stack shows a screen as a sheet (presentation: 'modal'): a page sheet on iOS, a bottom sheet on Android, with detents and a grabber. The CSS inside is laid out and painted as on any screen."}</P>
        <NativeSheetButton />
      </Section>
    </Screen>
  )
}

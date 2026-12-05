import { Example, Lead, P, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import FontsCss from './fonts/fonts.css?source'
import { Weights } from './fonts/Weights'
import WeightsCode from './fonts/Weights.tsx?source'
import { Icons } from './fonts/Icons'
import IconsCode from './fonts/Icons.tsx?source'
import { Features } from './fonts/Features'
import FeaturesCode from './fonts/Features.tsx?source'

export function FontsPage() {
  return (
    <Screen>
      <Lead>{"Fonts the app ships, declared with @font-face as on the web: the stylesheet names the files, and they are packaged with the app. No Info.plist entry, no asset configuration, no call from JavaScript."}</Lead>
      <Support ios="yes" android="yes" note="A face lighter than bold is emboldened for a bold text on Android only: on iOS give the bold face or a variable font." />
      <Section title="A variable font">
        <P>{"font-weight: 100 900 on the face says the file covers every weight: the text's weight sets the font's wght axis. A missing italic is slanted, as browsers do."}</P>
        <Example code={`${FontsCss}\n\n${WeightsCode}`}>
          <Weights />
        </Example>
      </Section>
      <Section title="An icon font">
        <P>{"An icon font is a font: a glyph of a private-use code point is text, with the text's color and size. In a font-family list the text font comes first and the icon font draws the characters it lacks."}</P>
        <Example code={IconsCode}>
          <Icons />
        </Example>
      </Section>
      <Section title="Font features">
        <P>{"font-feature-settings and the font-variant utilities reach the face's OpenType features."}</P>
        <Example code={FeaturesCode}>
          <Features />
        </Example>
      </Section>
    </Screen>
  )
}

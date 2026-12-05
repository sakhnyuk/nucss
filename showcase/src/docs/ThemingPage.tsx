import { Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { AppScheme } from './theming/AppScheme'
import AppSchemeCode from './theming/AppScheme.tsx?source'
import { Island } from './theming/Island'
import IslandCode from './theming/Island.tsx?source'

export function ThemingPage() {
  return (
    <Screen>
      <Lead>{"A theme is CSS: custom properties for the tokens, light-dark() for the two schemes, and classes that set them. A class on the document root themes the app; the same class on any view themes what is under it."}</Lead>
      <Support ios="yes" android="yes" />
      <Section title="A theme on an island">
        <Example code={IslandCode} description={"The same sample three times: only the classes around it differ. light and dark set color-scheme, theme-blue and theme-rose the accent tokens; custom properties and light-dark() resolve for each subtree, so everything under the class follows, with no provider and no render. An island restates bg-background and text-foreground, as the app's root does. In React Native the same takes a theme context around the island, read by every component under it."}>
          <Island />
        </Example>
      </Section>
      <Section title="The whole app">
        <Example code={AppSchemeCode} description={"The round button in the corner of every screen does this. The app's ThemeProvider tells the platform, so native bars, sheets and the keyboard follow, and puts dark on the document root: the engine restyles every screen, and only what reads the theme in JS, as the sentence here does, renders again. The Theme tab has the full setting: the system's scheme, the color themes, the radius."}>
          <AppScheme />
        </Example>
      </Section>
    </Screen>
  )
}

import { Example, Lead, P, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { Chart } from './values/Chart'
import ChartCode from './values/Chart.tsx?source'

export function ValuesPage() {
  return (
    <Screen>
      <Lead>{"A component that takes no class (a chart, an icon, a navigation bar's tint) reads a CSS variable's value in JS: useCSSVariable gives the value the engine computed at the root and renders again when it changes. Switch the theme: the bars follow."}</Lead>
      <Support ios="yes" android="yes" />
      <Section title="useCSSVariable">
        <P>{'Colors come as #rrggbbaa, lengths as points, anything else as CSS text.'}</P>
        <Example code={ChartCode}>
          <Chart />
        </Example>
        <P>{"useCSSVariable reads the document root (:root), as getComputedStyle(document.documentElement) does on the web. The app puts its theme there (documentElement.classList: dark, theme-blue), so the chart takes the color theme and the scheme."}</P>
      </Section>
    </Screen>
  )
}

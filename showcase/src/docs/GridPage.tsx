import { Example, Lead, P, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { Cols } from './grid/Cols'
import ColsCode from './grid/Cols.tsx?source'
import { Span } from './grid/Span'
import SpanCode from './grid/Span.tsx?source'
import { AutoFill } from './grid/AutoFill'
import AutoFillCode from './grid/AutoFill.tsx?source'
import { Areas } from './grid/Areas'
import AreasCode from './grid/Areas.tsx?source'
import AreasCss from './grid/areas.css?source'

export function GridPage() {
  return (
    <Screen>
      <Lead>{"CSS grid lays children out in rows and columns: fixed tracks, fr units, minmax(), spans, named areas and auto-placement, as on the web."}</Lead>
      <Support ios="yes" android="yes" />
      <Section title="Columns">
        <Example code={ColsCode}>
          <Cols />
        </Example>
      </Section>
      <Section title="Spanning">
        <Example code={SpanCode}>
          <Span />
        </Example>
      </Section>
      <Section title="Tracks that fit">
        <Example code={AutoFillCode} description={"repeat(auto-fill, minmax(72px, 1fr)): as many 72 pt columns as fit, sharing the rest."}>
          <AutoFill />
        </Example>
      </Section>
      <Section title="Named areas">
        <P>{"Tailwind has no utility for grid-template-areas: the CSS is written as CSS."}</P>
        <Example code={`${AreasCss}\n\n${AreasCode}`}>
          <Areas />
        </Example>
      </Section>
    </Screen>
  )
}

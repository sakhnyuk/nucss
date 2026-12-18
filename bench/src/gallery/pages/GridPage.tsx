// Page 2: CSS grid (css/02-grid.css).
import { View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Button, Buttons, Code, Label, Page, Section } from '../ui'

const range = (n: number) => Array.from({ length: n }, (_, i) => i + 1)

export function GridPage() {
  const [narrow, setNarrow] = useState(false)
  const [dash, setDash] = useState<'' | 'flip' | 'stacked'>('')
  const [dense, setDense] = useState(false)
  return (
    <Page intro="Grid layout from CSS: every size and position on this page comes from css/02-grid.css.">
      <Section
        title="auto-fill + minmax()"
        note="As many columns of at least 64px as fit, sharing the rest. Tap to narrow the container to 55%: the column count follows."
      >
        <Code>grid-template-columns: repeat(auto-fill, minmax(64px, 1fr))</Code>
        <View className={narrow ? 'gr-auto narrow' : 'gr-auto'}>
          {range(10).map((i) => (
            <View key={String(i)} className="box fill-blue">
              <Label>{String(i)}</Label>
            </View>
          ))}
        </View>
        <Button title={narrow ? 'Full width' : 'Narrow (55%)'} onTap={() => setNarrow((n) => !n)} />
      </Section>

      <Section
        title="auto-fill vs auto-fit"
        note="Three items each. auto-fill (top) keeps the empty columns; auto-fit (bottom) collapses them, so the items stretch."
      >
        <View className="gr-fill">
          {range(3).map((i) => (
            <View key={String(i)} className="box fill-teal">
              <Label>fill</Label>
            </View>
          ))}
        </View>
        <View className="gr-fit">
          {range(3).map((i) => (
            <View key={String(i)} className="box fill-purple">
              <Label>fit</Label>
            </View>
          ))}
        </View>
      </Section>

      <Section
        title="Named template areas"
        note='A dashboard drawn as text in grid-template-areas. The items only say which area they are; the buttons swap the template. On a screen 700px or wider the sidebar is wider (@media).'
      >
        <Code>{'"header header" "sidebar main" "footer footer"'}</Code>
        <View className={dash ? `gr-dash ${dash}` : 'gr-dash'}>
          <View className="box gr-header fill-blue">
            <Label>header</Label>
          </View>
          <View className="box gr-sidebar fill-teal">
            <Label>sidebar</Label>
          </View>
          <View className="box gr-main fill-green">
            <Label>main</Label>
          </View>
          <View className="box gr-footer fill-gray">
            <Label>footer</Label>
          </View>
        </View>
        <Buttons>
          <Button title="Sidebar left" onTap={() => setDash('')} tone={dash === '' ? 'blue' : 'gray'} />
          <Button title="Sidebar right" onTap={() => setDash('flip')} tone={dash === 'flip' ? 'blue' : 'gray'} />
          <Button title="Stacked" onTap={() => setDash('stacked')} tone={dash === 'stacked' ? 'blue' : 'gray'} />
        </Buttons>
      </Section>

      <Section
        title="Spans and explicit lines"
        note="Four columns, 40px rows. 1 / -1 spans every column; span 2 takes two tracks; the orange item is pinned to column 4, rows 4–5, and auto-placed items flow around it."
      >
        <View className="gr-spans">
          <View className="box gr-full fill-blue">
            <Label>1 / -1</Label>
          </View>
          <View className="box gr-r2 fill-purple">
            <Label>row span 2</Label>
          </View>
          <View className="box gr-c2 fill-teal">
            <Label>span 2</Label>
          </View>
          <View className="box fill-gray">
            <Label>a</Label>
          </View>
          <View className="box fill-gray">
            <Label>b</Label>
          </View>
          <View className="box fill-gray">
            <Label>c</Label>
          </View>
          <View className="box gr-c3 fill-teal">
            <Label>span 3</Label>
          </View>
          <View className="box gr-pin fill-orange">
            <Label>col 4</Label>
          </View>
          <View className="box fill-gray">
            <Label>d</Label>
          </View>
        </View>
      </Section>

      <Section
        title="grid-auto-flow: dense"
        note="Items of widths 2, 3, 1, 2, 1, 3, 1 in four columns. With `row` the holes stay; tap for `row dense` and the small items move back to fill them (the numbers are source order)."
      >
        <Code>{dense ? 'grid-auto-flow: row dense' : 'grid-auto-flow: row'}</Code>
        <View className={dense ? 'gr-dense on' : 'gr-dense'}>
          {[2, 3, 1, 2, 1, 3, 1].map((span, i) => (
            <View
              key={String(i)}
              className={span === 1 ? 'box fill-orange' : span === 2 ? 'box gr-c2 fill-blue' : 'box gr-c3 fill-blue'}
            >
              <Label>{String(i + 1)}</Label>
            </View>
          ))}
        </View>
        <Button title={dense ? 'Sparse (row)' : 'Dense (row dense)'} onTap={() => setDense((d) => !d)} />
      </Section>
    </Page>
  )
}

// Page 7: units and math functions (css/07-units.css).
import { Text, View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Button, Code, Label, Page, Section, type Tone } from '../ui'

function Bar({ className, label, tone = 'blue' }: { className: string; label: string; tone?: Tone }) {
  return (
    <View className={`un-bar ${className} fill-${tone} r-4`}>
      <Label>{label}</Label>
    </View>
  )
}

export function UnitsPage() {
  const [narrow, setNarrow] = useState(false)
  const [big, setBig] = useState(false)
  const [video, setVideo] = useState(false)
  const [cq, setCq] = useState(false)
  return (
    <Page intro="Units and math functions from css/07-units.css. Labels are the declared widths.">
      <Section title="Percentages" note="Of the containing block's width.">
        <Bar className="un-p25" label="25%" />
        <Bar className="un-p50" label="50%" />
        <Bar className="un-p75" label="75%" />
      </Section>

      <Section title="calc()" note="Mixes % with px and rem; the last one is a quarter of a row with three 8px gaps.">
        <Bar className="un-calc1" label="calc(100% - 64px)" tone="teal" />
        <Bar className="un-calc2" label="calc(50% + 2rem)" tone="teal" />
        <Bar className="un-calc3" label="¼ row" tone="teal" />
      </Section>

      <Section
        title="min(), max(), clamp()"
        note="min(100%, 220px), max(40%, 120px), clamp(100px, 60%, 240px). Narrow the container to 50%: min() switches from 220px to 100%, max() from 40% to its 120px floor, clamp() stays between 100px and 240px."
      >
        <View className={`${narrow ? 'un-box narrow' : 'un-box'} fill-softer`}>
          <Bar className="un-min" label="min()" tone="purple" />
          <Bar className="un-max" label="max()" tone="purple" />
          <Bar className="un-clamp" label="clamp()" tone="purple" />
        </View>
        <Button title={narrow ? 'Container 100%' : 'Container 50%'} onTap={() => setNarrow((n) => !n)} />
      </Section>

      <Section
        title="em and rem"
        note="The host's font-size goes 16px → 24px: 8em grows from 128 to 192px, 8rem stays. rem follows the system text size: change it in Settings › Accessibility › Display & Text Size › Larger Text."
      >
        <Code>{big ? '.un-em-host { font-size: 24px }' : '.un-em-host { font-size: 16px }'}</Code>
        <View className={big ? 'un-em-host big' : 'un-em-host'}>
          <Bar className="un-em" label="8em" tone="orange" />
          <Bar className="un-rem" label="8rem" tone="orange" />
          <View className="un-em-pad fill-soft">
            <View className="box fill-orange r-6">
              <Label>padding: 0.5em</Label>
            </View>
          </View>
        </View>
        <Button title={big ? 'font-size: 16px' : 'font-size: 24px'} onTap={() => setBig((b) => !b)} />
      </Section>

      <Section title="Viewport units" note="Of the window: rotate the device (or use split view on iPad) and they change.">
        <Bar className="un-vw" label="50vw" tone="green" />
        <Bar className="un-vh" label="width: 20vh" tone="green" />
        <View className="un-vmin fill-green" />
      </Section>

      <Section
        title="aspect-ratio"
        note="Grid cells with aspect-ratio: 1 are square; the wide box is 16 / 9 of whatever width it gets. Tap to halve its width."
      >
        <View className="un-squares">
          {[1, 2, 3, 4].map((i) => (
            <View key={String(i)} className="box fill-blue">
              <Label>1 / 1</Label>
            </View>
          ))}
        </View>
        <View className={`${video ? 'box un-video narrow' : 'box un-video'} fill-purple`}>
          <Label>16 / 9</Label>
        </View>
        <Button title={video ? 'Width 100%' : 'Width 50%'} onTap={() => setVideo((v) => !v)} />
      </Section>

      <Section
        title="@container and cq units"
        note="The card asks its container, not the window: a row from 260px of container width, a column below. The bar is 50cqw: half the container. Narrow the container to 50%."
      >
        <View className={`${cq ? 'un-cq narrow' : 'un-cq'} fill-softer`}>
          <View className="un-cq-card">
            <View className="un-cq-thumb fill-teal r-4" />
            <Text className="un-cq-text">Container query</Text>
          </View>
          <Bar className="un-cq-bar" label="50cqw" tone="teal" />
        </View>
        <Button title={cq ? 'Container 100%' : 'Container 50%'} onTap={() => setCq((c) => !c)} />
      </Section>

      <Section
        title="min-content, max-content, fit-content"
        note="Widths from the content: its longest word, all of it on one line, and the space available clamped between the two."
      >
        <View className="un-fit un-fit-min fill-orange r-4">
          <Text className="un-fit-text">each word on its own line</Text>
        </View>
        <View className="un-fit un-fit-max fill-orange r-4">
          <Text className="un-fit-text">all of it on one line</Text>
        </View>
        <View className="un-fit un-fit-fit fill-orange r-4">
          <Text className="un-fit-text">as wide as it needs</Text>
        </View>
      </Section>

      <Section
        title="env(safe-area-inset-*)"
        note="Bars as high as the window's top and bottom safe areas (with a 4px floor from max()). On a phone in portrait the top one is the status bar's height."
      >
        <View className="un-safe-top fill-red r-2" />
        <Code>top</Code>
        <View className="un-safe-bottom fill-red r-2" />
        <Code>bottom</Code>
      </Section>
    </Page>
  )
}

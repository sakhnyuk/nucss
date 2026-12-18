// Page 10: painting from CSS (css/10-paint.css). Nothing on this page uses the `style` prop or Text's own color and
// font props: every color, border, shadow, font and transform comes from a className.
import { Text, View } from '@nucss/nitro-ui'
import type { ReactNode } from 'react'
import { Tap } from '../ui'

function Section({ title, note, children }: { title: string; note: string; children: ReactNode }) {
  return (
    <View className="section">
      <Text className="pt-h h">{title}</Text>
      <Text className="pt-note note">{note}</Text>
      {children}
    </View>
  )
}

function Tile({ className, caption, on }: { className: string; caption: string; on?: 'light' | 'ink' }) {
  return (
    <View className={`pt-tile ${className}${on === 'light' ? ' on-light' : on === 'ink' ? ' ink' : ''}`}>
      <Text className="pt-cap">{caption}</Text>
    </View>
  )
}

export function PaintPage() {
  return (
    <View className="page pt-page">
      <Text className="pt-note intro">
        Painting from css/10-paint.css only: no style prop, no text color or font props on this page.
      </Text>

      <Section title="Backgrounds" note="background-color, gradients (linear, radial, conic, repeating), color-mix() and light-dark().">
        <View className="pt-row">
          <Tile className="pt-solid" caption="solid" />
          <Tile className="pt-alpha" caption="40% alpha" />
          <Tile className="pt-linear" caption="linear" />
          <Tile className="pt-radial" caption="radial" />
          <Tile className="pt-conic" caption="conic" />
          <Tile className="pt-stripes" caption="repeating" />
          <Tile className="pt-mix" caption="color-mix" />
          <Tile className="pt-scheme" caption="light-dark" />
        </View>
      </Section>

      <Section title="Images" note="url() of an SVG beside the CSS as a mask (an icon in the text's color), a data: SVG as a repeated background.">
        <View className="pt-row">
          <View className="pt-icons">
            <View className="pt-icon" />
            <View className="pt-icon big blue" />
            <View className="pt-icon green" />
          </View>
          <Tile className="pt-dots" caption="data: SVG" on="light" />
        </View>
      </Section>

      <Section title="Borders and corners" note="Per-side widths and colors, dashed, dotted, double, percent and elliptical radii, outline.">
        <View className="pt-row">
          <Tile className="pt-border" caption="solid 3px" on="ink" />
          <Tile className="pt-sides" caption="four sides" on="ink" />
          <Tile className="pt-dashed" caption="dashed" on="ink" />
          <Tile className="pt-dotted" caption="dotted" on="ink" />
          <Tile className="pt-double" caption="double" on="ink" />
          <Tile className="pt-pill" caption="50%" />
          <Tile className="pt-ellipse" caption="40px / 20px" />
          <Tile className="pt-corners" caption="0 24px" />
          <Tile className="pt-outline" caption="outline" on="ink" />
        </View>
      </Section>

      <Section title="Shadows" note="box-shadow: one, several with spread, inset, a glow.">
        <View className="pt-row pt-shadows">
          <Tile className="pt-card pt-shadow" caption="one" on="ink" />
          <Tile className="pt-card pt-shadow-2" caption="two" on="ink" />
          <Tile className="pt-card pt-inset" caption="inset" on="ink" />
          <Tile className="pt-glow" caption="glow" on="light" />
        </View>
      </Section>

      <Section title="Text" note="The page root sets color; texts inherit it. The blue card sets white for everything inside.">
        <View className="pt-texts">
          <Text className="pt-big">Big and heavy</Text>
          <Text className="pt-serif">An italic serif line</Text>
          <Text className="pt-upper">Uppercase with tracking</Text>
          <Text className="pt-under">Underlined in red</Text>
          <Text className="pt-strike">Struck through, muted</Text>
          <Text className="pt-colored">A color of its own</Text>
          <Text className="pt-center">text-align: center</Text>
          <Text className="pt-right">text-align: right</Text>
          <Text className="pt-tall">
            line-height: 28px on a longer line that wraps onto a second one, so the spacing between them shows.
          </Text>
          <View className="pt-inherit-card">
            <Text>Inherited white</Text>
            <Text className="pt-small">and a smaller line at 80% opacity</Text>
          </View>
        </View>
      </Section>

      <Section title="Effects" note="opacity and transform (rotate, scale, skew).">
        <View className="pt-row">
          <Tile className="pt-faded" caption="opacity .4" />
          <Tile className="pt-rotated" caption="rotate" />
          <Tile className="pt-scaled" caption="scale .8" />
          <Tile className="pt-skewed" caption="skewX" />
        </View>
      </Section>

      <Section title="States" note=":active changes the background and the shadow while pressed.">
        <Tap className="pt-press" onTap={() => {}}>
          <Text className="pt-cap">Press me</Text>
        </Tap>
      </Section>
    </View>
  )
}

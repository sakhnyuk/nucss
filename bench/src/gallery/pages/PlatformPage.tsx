// Page "Platform": the platform's color and text style roles, the CSS system colors mapped onto them, and the values
// JS reads from the root (css/15-platform.css; docs/JS-VALUES.md).
import { getCSSVariable, Text, useColorScheme, useCSSVariable, View } from '@nucss/nitro-ui'
import { Code, Page, Section } from '../ui'

const ROLES = [
  'label', 'secondary-label', 'tertiary-label', 'quaternary-label', 'placeholder', 'link', 'accent', 'on-accent',
  'separator', 'background', 'secondary-background', 'tertiary-background', 'grouped-background',
  'secondary-grouped-background', 'fill', 'secondary-fill', 'system-red', 'system-orange', 'system-yellow',
  'system-green', 'system-teal', 'system-blue', 'system-indigo', 'system-purple', 'system-pink', 'system-gray',
]
const SYSTEM = [
  'Canvas', 'CanvasText', 'AccentColor', 'AccentColorText', 'LinkText', 'ButtonFace', 'ButtonText', 'ButtonBorder',
  'Field', 'FieldText', 'GrayText', 'Highlight', 'HighlightText', 'SelectedItem', 'SelectedItemText', 'Mark', 'MarkText',
]

function Swatch({ name, value }: { name: string; value?: string }) {
  return (
    <View className="pl-swatch">
      <View className={`pl-chip pl-${name}`} />
      <Text className="pl-name">{name}</Text>
      {value !== undefined ? <Text className="pl-name">{value}</Text> : null}
    </View>
  )
}

export function PlatformPage() {
  const scheme = useColorScheme()
  const ink = useCSSVariable('--pl-ink')
  const brand = useCSSVariable('--pl-brand')
  const gap = useCSSVariable('--pl-gap')
  const columns = useCSSVariable('--pl-columns')
  return (
    <Page intro="The platform's roles (var(--label), var(--accent) …), the CSS system colors on them, and the values JS reads with useCSSVariable. iOS: UIKit's system colors; Android: Material 3, the wallpaper's colors where the system has them.">
      <Section title="Values in JS" note="useCSSVariable reads the root's value as the engine computed it: a color as #rrggbbaa (a role resolved now), a length in points, else text.">
        <Code>{`useColorScheme() → ${scheme}
useCSSVariable('--pl-ink') → ${String(ink)}   (var(--label))
useCSSVariable('--pl-brand') → ${String(brand)}
useCSSVariable('--pl-gap') → ${String(gap)}   (1.25rem)
useCSSVariable('--pl-columns') → ${String(columns)}   (2 from 600 pt wide, @media)
getCSSVariable('--pl-missing') → ${String(getCSSVariable('--pl-missing'))}`}</Code>
      </Section>
      <Section title="Color roles" note="var(--<role>) in any color property.">
        <View className="pl-swatches">
          {ROLES.map((r) => (
            <Swatch key={r} name={r} />
          ))}
        </View>
      </Section>
      <Section title="CSS system colors" note="Canvas, CanvasText, AccentColor … compile to the roles (docs/JS-VALUES.md has the table).">
        <View className="pl-swatches">
          {SYSTEM.map((s) => (
            <Swatch key={s} name={s} />
          ))}
        </View>
        <View className="pl-button">
          <Text className="pl-button-text">AccentColor button</Text>
        </View>
        <View className="pl-field">
          <Text className="pl-field-text">Field with GrayText</Text>
        </View>
        <View className="pl-mark">
          <Text className="pl-mark-text">Mark and MarkText</Text>
        </View>
      </Section>
      <Section title="Text style roles" note="font-size and font-weight: var(--font-<style>), following the user's text size.">
        <Text className="pl-large-title">Large title</Text>
        <Text className="pl-headline">Headline</Text>
        <Text className="pl-body">Body text in the platform's body style.</Text>
        <Text className="pl-footnote">Footnote, secondary label.</Text>
      </Section>
    </Page>
  )
}

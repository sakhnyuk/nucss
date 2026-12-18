// Page 6: custom properties and theming (css/06-theme.css).
import { Text, View } from '@nucss/nitro-ui'
import { useColorScheme } from 'nitro-ui-renderer'
import { useState } from 'react'
import { Button, Buttons, Code, Label, Page, Section } from '../ui'

const themes = ['compact', 'default', 'spacious'] as const
type Theme = (typeof themes)[number]

export function ThemePage() {
  const [theme, setTheme] = useState<Theme>('default')
  const scheme = useColorScheme()
  return (
    <Page
      className={theme === 'default' ? 'th-page' : `th-page ${theme}`}
      intro="Custom properties from css/06-theme.css. The theme is one class on this page's root; it only sets variables, and every rule below reads them."
    >
      <Section
        title="A theme switch"
        note="--space, --tile and --cols per theme. The grid's columns are repeat(var(--cols), 1fr), its gap and padding var(--space), the cards' height var(--tile)."
      >
        <Buttons>
          {themes.map((t) => (
            <Button key={t} title={t} onTap={() => setTheme(t)} tone={t === theme ? 'blue' : 'gray'} />
          ))}
        </Buttons>
        <Code>{`.th-page${theme === 'default' ? '' : `.${theme}`} → ${
          theme === 'compact' ? '--space: 4px; --tile: 36px; --cols: 4' : theme === 'spacious' ? '--space: 24px; --tile: 88px; --cols: 2' : '--space: 12px; --tile: 56px; --cols: 3'
        }`}</Code>
        <View className="th-cards fill-softer">
          {[1, 2, 3, 4, 5, 6].map((i) => (
            <View key={String(i)} className="th-card fill-blue">
              <Label>{String(i)}</Label>
            </View>
          ))}
        </View>
      </Section>

      <Section
        title="Spacing from the variable, calc() on it"
        note=".th-stack > * + * { margin-top: var(--space) } and padding-left: calc(var(--space) * 2). The second stack sets --space: 2px for itself only."
      >
        <View className="th-stack">
          <View className="box fill-teal">
            <Label>one</Label>
          </View>
          <View className="box fill-teal">
            <Label>two</Label>
          </View>
          <View className="box fill-teal">
            <Label>three</Label>
          </View>
        </View>
        <Code>{'.th-local { --space: 2px }'}</Code>
        <View className="th-stack th-local">
          <View className="box fill-purple">
            <Label>one</Label>
          </View>
          <View className="box fill-purple">
            <Label>two</Label>
          </View>
          <View className="box fill-purple">
            <Label>three</Label>
          </View>
        </View>
      </Section>

      <Section title="var() with a fallback" note="gap: var(--th-missing, var(--space)): the first variable is never set, so the gap follows the theme.">
        <View className="th-fallback">
          <View className="box fill-orange" />
          <View className="box fill-orange" />
          <View className="box fill-orange" />
        </View>
      </Section>

      <Section
        title="light-dark() and prefers-color-scheme"
        note="Switch the system appearance (Settings › Display & Brightness, or Control Center) and come back. The bar is light-dark(16px, 56px) high; the line below is chosen by @media (prefers-color-scheme) with display: none. The Overview page's grid gap also widens in dark mode."
      >
        <Code>{`useColorScheme(): ${scheme}`}</Code>
        <View className="th-scheme fill-blue r-4" />
        <Text className="th-in-light fs-15 ink-orange">
          CSS says: light
        </Text>
        <Text className="th-in-dark fs-15 ink-blue">
          CSS says: dark
        </Text>
      </Section>
    </Page>
  )
}

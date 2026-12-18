// The Theme tab: the app's color scheme, color theme and radius, and the tokens they set.
import { Text, View } from '@nucss/nitro-ui'
import { Chips, Lead, Section } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { colorThemes, radii, useTheme } from './ThemeProvider'

const tokens = [
  ['background', 'bg-background', 'text-foreground'],
  ['card', 'bg-card', 'text-card-foreground'],
  ['primary', 'bg-primary', 'text-primary-foreground'],
  ['secondary', 'bg-secondary', 'text-secondary-foreground'],
  ['muted', 'bg-muted', 'text-muted-foreground'],
  ['accent', 'bg-accent', 'text-accent-foreground'],
  ['destructive', 'bg-destructive', 'text-destructive-foreground'],
] as const

export function ThemeScreen() {
  const theme = useTheme()
  return (
    <Screen>
      <Lead>The whole app follows these. Light and dark go through the platform (its bars and sheets follow too); the scheme, the color theme and the radius are classes on the document root (documentElement, a web app's html element) that set shadcn's tokens.</Lead>
      <Section title="Appearance">
        <Chips label="Color scheme" options={['system', 'light', 'dark'] as const} value={theme.scheme} onChange={theme.setScheme} />
        <Chips label="Color theme" options={colorThemes} value={theme.color} onChange={theme.setColor} />
        <Chips label="Radius" options={radii} value={theme.radius} onChange={theme.setRadius} />
      </Section>
      <Section title="Tokens">
        <View className="flex flex-col gap-2">
          {tokens.map(([name, bg, fg]) => (
            <View key={name} className={`flex flex-row items-center justify-between rounded-lg border border-border px-3 py-3 ${bg}`}>
              <Text className={`text-subheadline font-medium ${fg}`}>{name}</Text>
              <Text className={`font-mono text-xs ${fg}`}>{`${bg} ${fg}`}</Text>
            </View>
          ))}
          <View className="flex flex-row gap-2">
            {(['bg-chart-1', 'bg-chart-2', 'bg-chart-3', 'bg-chart-4', 'bg-chart-5'] as const).map((c) => (
              <View key={c} className={`h-10 flex-1 rounded-md ${c}`} />
            ))}
          </View>
          <View className="flex flex-row gap-2">
            <View className="h-12 flex-1 rounded-sm border border-input bg-background" />
            <View className="h-12 flex-1 rounded-md border border-input bg-background" />
            <View className="h-12 flex-1 rounded-lg border border-input bg-background" />
            <View className="h-12 flex-1 rounded-xl border-2 border-ring bg-background" />
          </View>
        </View>
      </Section>
    </Screen>
  )
}

import { Text, useCSSVariable, useColorScheme, View } from '@nucss/nitro-ui'

const data = [40, 72, 55, 90, 64]

export function Chart() {
  // #region example
  const scheme = useColorScheme()
  const colors = [
    useCSSVariable('--chart-1'),
    useCSSVariable('--chart-2'),
    useCSSVariable('--chart-3'),
    useCSSVariable('--chart-4'),
    useCSSVariable('--chart-5'),
  ]
  const primary = useCSSVariable('--primary')
  // #endregion
  return (
    <View className="flex flex-col gap-3">
      <View className="flex h-28 flex-row items-end gap-2">
        {data.map((value, i) => (
          // A chart drawn by JS: each bar's color is a CSS variable's value, through NitroUI's own style prop.
          <View key={i} className="flex-1 rounded-t-md" style={{ background: typeof colors[i] === 'string' ? colors[i] : undefined }} layout={{ height: `${value}%` }} />
        ))}
      </View>
      <Text className="font-mono text-xs text-muted-foreground">{`scheme: ${scheme}\n--primary: ${String(primary)}\n--chart-1: ${String(colors[0])}`}</Text>
    </View>
  )
}

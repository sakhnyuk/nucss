import { Text, View } from '@nucss/nitro-ui'

export function Structural() {
  return (
    // #region example
    <View className="overflow-hidden rounded-lg border border-border">
      <Text className="px-3 py-2 odd:bg-muted first:font-bold last:italic">first</Text>
      <Text className="px-3 py-2 odd:bg-muted first:font-bold last:italic">second</Text>
      <Text className="px-3 py-2 odd:bg-muted first:font-bold last:italic">third</Text>
      <Text className="px-3 py-2 odd:bg-muted first:font-bold last:italic">last</Text>
    </View>
    // #endregion
  )
}

import { Text, View } from '@nucss/nitro-ui'

export function Has() {
  return (
    // #region example
    <View className="flex flex-row gap-3">
      <View className="flex-1 rounded-lg border border-border p-3 has-[.badge]:ring-2 has-[.badge]:ring-pink-500">
        <Text className="badge self-start rounded bg-pink-500 px-1.5 text-xs text-white">new</Text>
      </View>
      <View className="flex-1 rounded-lg border border-border p-3 has-[.badge]:ring-2 has-[.badge]:ring-pink-500">
        <Text className="text-xs">no badge</Text>
      </View>
    </View>
    // #endregion
  )
}

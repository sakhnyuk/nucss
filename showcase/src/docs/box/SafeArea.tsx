import { Text, View } from '@nucss/nitro-ui'

export function SafeArea() {
  return (
    // #region example
    <View className="flex flex-row gap-3">
      <View className="flex-1 rounded bg-teal-500 pt-[env(safe-area-inset-top)]">
        <Text className="rounded bg-white/80 p-1 text-xs">top inset</Text>
      </View>
      <View className="flex-1 rounded bg-teal-500 pb-[max(env(safe-area-inset-bottom),1rem)]">
        <Text className="rounded bg-white/80 p-1 text-xs">bottom, at least 1rem</Text>
      </View>
    </View>
    // #endregion
  )
}

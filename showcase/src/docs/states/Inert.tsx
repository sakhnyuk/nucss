import { View } from '@nucss/nitro-ui'

export function Inert() {
  return (
    // #region example
    <View className="flex flex-row gap-3">
      <View className="h-10 flex-1 rounded bg-emerald-500 inert:opacity-30" />
      <View inert className="h-10 flex-1 rounded bg-emerald-500 inert:opacity-30" />
    </View>
    // #endregion
  )
}

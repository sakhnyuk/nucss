import { View } from '@nucss/nitro-ui'

export function Margins() {
  return (
    // #region example
    <View className="rounded-lg bg-muted p-3">
      <View className="mb-4 h-8 rounded bg-orange-500" />
      <View className="mt-6 h-8 rounded bg-orange-500" />
      <View className="mx-auto mt-3 h-8 w-1/2 rounded bg-orange-300" />
    </View>
    // #endregion
  )
}

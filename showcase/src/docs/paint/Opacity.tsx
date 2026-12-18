import { View } from '@nucss/nitro-ui'

export function Opacity() {
  return (
    // #region example
    <View className="flex flex-row gap-2">
      <View className="h-12 flex-1 rounded bg-indigo-500 opacity-100" />
      <View className="h-12 flex-1 rounded bg-indigo-500 opacity-75" />
      <View className="h-12 flex-1 rounded bg-indigo-500 opacity-50" />
      <View className="h-12 flex-1 rounded bg-indigo-500 opacity-25" />
    </View>
    // #endregion
  )
}

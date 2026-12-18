import { View } from '@nucss/nitro-ui'

export function Inline() {
  return (
    // #region example
    <View className="flex flex-col gap-2">
      <View className="h-8 w-full rounded bg-indigo-500" />
      <View className="h-8 w-full rounded bg-indigo-500" layout={{ width: 120 }} />
    </View>
    // #endregion
  )
}

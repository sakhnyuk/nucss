import { View } from '@nucss/core'

export function Children() {
  return (
    // #region example
    <View className="flex flex-row gap-2 *:size-10 *:rounded-md *:bg-amber-500">
      <View />
      <View />
      <View />
    </View>
    // #endregion
  )
}

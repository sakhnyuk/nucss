import { View } from '@nucss/nitro-ui'

export function Absolute() {
  return (
    // #region example
    <View className="relative h-40 rounded-lg bg-muted">
      <View className="absolute top-3 left-3 size-12 rounded-md bg-pink-500" />
      <View className="absolute right-3 bottom-3 size-12 rounded-md bg-pink-500" />
      <View className="absolute inset-x-16 top-14 h-10 rounded-md bg-indigo-500" />
    </View>
    // #endregion
  )
}

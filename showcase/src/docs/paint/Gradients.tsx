import { View } from '@nucss/nitro-ui'

export function Gradients() {
  return (
    // #region example
    <View className="flex flex-col gap-2">
      <View className="h-12 rounded-lg bg-linear-to-r from-indigo-500 via-purple-500 to-pink-500" />
      <View className="h-12 rounded-lg bg-linear-45 from-sky-400 to-emerald-400" />
      <View className="h-24 rounded-lg bg-radial from-amber-300 to-rose-600" />
      <View className="h-24 rounded-lg bg-conic from-red-500 via-yellow-400 to-red-500" />
    </View>
    // #endregion
  )
}

import { View } from '@nucss/nitro-ui'

export function Shadows() {
  return (
    // #region example
    <View className="flex flex-row flex-wrap gap-5">
      <View className="size-16 rounded-lg bg-card shadow-sm" />
      <View className="size-16 rounded-lg bg-card shadow-lg" />
      <View className="size-16 rounded-lg bg-card shadow-xl shadow-indigo-500/40" />
      <View className="size-16 rounded-lg bg-card ring-4 ring-pink-500/50" />
      <View className="size-16 rounded-lg bg-card outline-2 outline-offset-4 outline-sky-500" />
      <View className="size-16 rounded-lg bg-muted inset-shadow-sm" />
    </View>
    // #endregion
  )
}

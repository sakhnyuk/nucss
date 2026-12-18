import { View } from '@nucss/nitro-ui'

export function Palette() {
  return (
    // #region example
    <View className="flex flex-col gap-2">
      <View className="flex flex-row gap-1">
        <View className="h-10 flex-1 rounded bg-sky-100" />
        <View className="h-10 flex-1 rounded bg-sky-300" />
        <View className="h-10 flex-1 rounded bg-sky-500" />
        <View className="h-10 flex-1 rounded bg-sky-700" />
        <View className="h-10 flex-1 rounded bg-sky-900" />
      </View>
      <View className="flex flex-row gap-1">
        <View className="h-10 flex-1 rounded bg-pink-500/100" />
        <View className="h-10 flex-1 rounded bg-pink-500/75" />
        <View className="h-10 flex-1 rounded bg-pink-500/50" />
        <View className="h-10 flex-1 rounded bg-pink-500/25" />
        <View className="h-10 flex-1 rounded bg-pink-500/10" />
      </View>
    </View>
    // #endregion
  )
}

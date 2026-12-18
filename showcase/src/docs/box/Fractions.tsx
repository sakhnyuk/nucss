import { View } from '@nucss/nitro-ui'

export function Fractions() {
  return (
    // #region example
    <View className="flex flex-col gap-2">
      <View className="flex flex-row gap-2">
        <View className="h-8 w-1/3 rounded bg-sky-500" />
        <View className="h-8 w-2/3 rounded bg-sky-300" />
      </View>
      <View className="aspect-video w-full rounded-lg bg-linear-to-br from-indigo-500 to-pink-500" />
    </View>
    // #endregion
  )
}

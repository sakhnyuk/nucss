import { View } from '@nucss/nitro-ui'

export function Borders() {
  return (
    // #region example
    <View className="flex flex-row flex-wrap gap-3">
      <View className="size-16 rounded-none border-2 border-indigo-500" />
      <View className="size-16 rounded-xl border-4 border-dashed border-pink-500" />
      <View className="size-16 rounded-full border-4 border-dotted border-sky-500" />
      <View className="size-16 rounded-tl-3xl rounded-br-3xl border-t-4 border-l-4 border-amber-500" />
      <View className="size-16 rounded-lg border-4 border-double border-teal-500" />
    </View>
    // #endregion
  )
}

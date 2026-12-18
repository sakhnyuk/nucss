import { View } from '@nucss/nitro-ui'

export function Units() {
  return (
    // #region example
    <View className="flex flex-col gap-2">
      <View className="h-6 w-[20vw] rounded bg-teal-500" />
      <View className="h-6 w-[calc(100%-3rem)] rounded bg-teal-500" />
      <View className="h-6 w-[clamp(4rem,50%,12rem)] rounded bg-teal-500" />
      <View className="h-6 w-[min(10rem,80%)] rounded bg-teal-500" />
    </View>
    // #endregion
  )
}

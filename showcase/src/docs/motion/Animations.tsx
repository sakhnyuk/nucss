import { View } from '@nucss/nitro-ui'

export function Animations() {
  return (
    // #region example
    <View className="flex flex-row items-center justify-around">
      <View className="size-10 animate-spin rounded-md bg-indigo-500 motion-reduce:animate-none" />
      <View className="size-10 animate-pulse rounded-full bg-pink-500 motion-reduce:animate-none" />
      <View className="size-10 animate-bounce rounded-full bg-amber-500 motion-reduce:animate-none" />
      <View className="size-4 animate-ping rounded-full bg-sky-500 motion-reduce:animate-none" />
    </View>
    // #endregion
  )
}

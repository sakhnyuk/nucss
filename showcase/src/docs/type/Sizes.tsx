import { Text, View } from '@nucss/nitro-ui'

export function Sizes() {
  return (
    // #region example
    <View className="flex flex-col gap-1">
      <Text className="text-xs">text-xs</Text>
      <Text className="text-base font-medium">text-base font-medium</Text>
      <Text className="text-2xl font-bold">text-2xl font-bold</Text>
      <Text className="text-4xl font-black tracking-tight">text-4xl</Text>
      <Text className="text-lg italic">text-lg italic</Text>
    </View>
    // #endregion
  )
}

import { Text, View } from '@nucss/nitro-ui'

export function Decoration() {
  return (
    // #region example
    <View className="flex flex-col gap-2">
      <Text className="underline decoration-pink-500 decoration-2 underline-offset-4">underline decoration-2 underline-offset-4</Text>
      <Text className="line-through decoration-red-500">line-through</Text>
      <Text className="underline decoration-dashed decoration-sky-500">decoration-dashed</Text>
      <Text className="overline decoration-indigo-500">overline</Text>
    </View>
    // #endregion
  )
}

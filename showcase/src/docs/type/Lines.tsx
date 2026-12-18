import { Text, View } from '@nucss/nitro-ui'

export function Lines() {
  return (
    // #region example
    <View className="flex flex-col gap-3">
      <Text className="text-sm leading-7">leading-7: the lines of this paragraph stand 28 pt apart, which is more than the text size asks.</Text>
      <Text className="text-sm tracking-widest uppercase">tracking-widest uppercase</Text>
      <Text className="text-center text-sm">text-center</Text>
      <Text className="truncate text-sm">truncate: one line, cut with an ellipsis where the box ends, however long the sentence goes on.</Text>
      <Text className="line-clamp-2 text-sm">line-clamp-2: this text is longer than two lines on a phone, so it stops at the end of the second line with an ellipsis, however much more there is to say.</Text>
    </View>
    // #endregion
  )
}

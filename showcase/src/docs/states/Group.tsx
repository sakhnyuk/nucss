import { Text, View } from '@nucss/nitro-ui'
import { Pressable } from '../../kit/pressable'

export function Group() {
  return (
    // #region example
    <Pressable className="group flex flex-row items-center gap-3 rounded-lg border border-border p-3">
      <View className="size-10 rounded-full bg-muted transition-colors group-active:bg-pink-500" />
      <Text className="text-foreground group-active:text-pink-600">Press the row</Text>
    </Pressable>
    // #endregion
  )
}

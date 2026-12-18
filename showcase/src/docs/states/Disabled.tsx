import { Text, View } from '@nucss/nitro-ui'
import { Pressable } from '../../kit/pressable'

export function Disabled() {
  return (
    // #region example
    <View className="flex flex-row gap-3">
      <Pressable disabled={false} className="flex h-11 flex-1 items-center justify-center rounded-md bg-indigo-500 enabled:active:bg-indigo-700 disabled:opacity-40">
        <Text className="text-white">enabled</Text>
      </Pressable>
      <Pressable disabled className="flex h-11 flex-1 items-center justify-center rounded-md bg-indigo-500 enabled:active:bg-indigo-700 disabled:opacity-40">
        <Text className="text-white">disabled</Text>
      </Pressable>
    </View>
    // #endregion
  )
}

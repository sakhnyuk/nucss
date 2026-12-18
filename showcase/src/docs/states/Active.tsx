import { Text } from '@nucss/nitro-ui'
import { Pressable } from '../../kit/pressable'

export function Active() {
  return (
    // #region example
    <Pressable className="flex h-14 items-center justify-center rounded-lg bg-indigo-500 transition-transform active:scale-95 active:bg-indigo-700">
      <Text className="font-medium text-white">active:scale-95</Text>
    </Pressable>
    // #endregion
  )
}

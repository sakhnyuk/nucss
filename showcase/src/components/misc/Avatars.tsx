import { View } from '@nucss/nitro-ui'
import { Avatar } from '../../kit/avatar'

export function Avatars() {
  return (
    // #region example
    <View className="flex flex-row items-center gap-3">
      <Avatar fallback="CN" />
      <Avatar fallback="LR" className="rounded-lg" />
      <View className="flex flex-row -space-x-2">
        <Avatar fallback="A" className="ring-2 ring-background" />
        <Avatar fallback="B" className="ring-2 ring-background" />
        <Avatar fallback="C" className="ring-2 ring-background" />
      </View>
    </View>
    // #endregion
  )
}

import { Text, View } from '@nucss/nitro-ui'
import './fonts.css'

export function Features() {
  return (
    // #region example
    <View className="flex flex-col gap-1">
      <Text className="inter text-xl">1,110.00 and 0O Il a</Text>
      <Text className="inter text-xl tabular-nums">1,110.00 tabular-nums</Text>
      <Text className="inter-alternates text-xl">1,110.00 and 0O Il a</Text>
    </View>
    // #endregion
  )
}

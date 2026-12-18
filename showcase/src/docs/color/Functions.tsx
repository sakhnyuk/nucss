import { View } from '@nucss/nitro-ui'
import './functions.css'

export function Functions() {
  return (
    // #region example
    <View className="flex flex-row gap-2">
      <View className="mix h-16 flex-1 rounded-lg" />
      <View className="lch h-16 flex-1 rounded-lg" />
      <View className="scheme h-16 flex-1 rounded-lg" />
    </View>
    // #endregion
  )
}

import { View } from '@nucss/core'
import './repeating.css'

export function Repeating() {
  return (
    // #region example
    <View className="flex flex-row gap-2">
      <View className="stripes aspect-square flex-1 rounded-lg" />
      <View className="rings aspect-square flex-1 rounded-lg" />
      <View className="rays aspect-square flex-1 rounded-lg" />
    </View>
    // #endregion
  )
}

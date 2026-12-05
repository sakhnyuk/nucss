import { View } from '@nucss/core'
import './keyframes.css'

export function Keyframes() {
  return (
    // #region example
    <View className="h-12 rounded-lg bg-muted">
      <View className="slide h-12 w-12 rounded-lg bg-teal-500" />
    </View>
    // #endregion
  )
}

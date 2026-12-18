import { View } from '@nucss/nitro-ui'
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

import { Text, View } from '@nucss/nitro-ui'
import './platform.css'

export function InCss() {
  return (
    // #region example
    <View className="platform-card">
      <Text>A card whose shape follows the platform: @media (platform: ios) and (platform: android) in a .css file</Text>
    </View>
    // #endregion
  )
}

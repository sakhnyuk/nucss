import { Text, View } from '@nucss/nitro-ui'
import './roles.css'

export function Roles() {
  return (
    // #region example
    <View className="flex flex-col gap-2">
      <View className="flex flex-row gap-2">
        <View className="h-10 flex-1 rounded bg-system-red" />
        <View className="h-10 flex-1 rounded bg-system-green" />
        <View className="h-10 flex-1 rounded bg-system-blue" />
        <View className="h-10 flex-1 rounded bg-secondary-fill" />
      </View>
      <View className="system-box rounded-lg p-3">
        <Text>Canvas, CanvasText and an AccentColor border</Text>
      </View>
    </View>
    // #endregion
  )
}

import { View } from '@nucss/nitro-ui'
import { Switch } from '../../kit/switch'
import { Label } from '../../kit/label'

export function SwitchDemo() {
  return (
    // #region example
    <View className="flex flex-col gap-4">
      <View className="flex flex-row items-center justify-between">
        <Label>Airplane mode</Label>
        <Switch />
      </View>
      <View className="flex flex-row items-center justify-between">
        <Label>Wi-Fi</Label>
        <Switch defaultChecked />
      </View>
    </View>
    // #endregion
  )
}

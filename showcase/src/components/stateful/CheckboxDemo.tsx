import { Text, View } from '@nucss/nitro-ui'
import { Checkbox } from '../../kit/checkbox'
import { Label } from '../../kit/label'

export function CheckboxDemo() {
  return (
    // #region example
    <View className="flex flex-col gap-5">
      <View className="flex flex-row items-center gap-3">
        <Checkbox />
        <Label>Accept terms and conditions</Label>
      </View>
      <View className="flex flex-row items-start gap-3">
        <Checkbox defaultChecked />
        <View className="flex flex-1 flex-col gap-1.5">
          <Label>Enable notifications</Label>
          <Text className="text-sm text-muted-foreground">You can enable or disable notifications at any time.</Text>
        </View>
      </View>
      <View className="flex flex-row items-center gap-3">
        <Checkbox disabled />
        <Label className="opacity-50">Disabled</Label>
      </View>
    </View>
    // #endregion
  )
}

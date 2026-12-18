import { View } from '@nucss/nitro-ui'
import { RadioGroup, RadioGroupItem } from '../../kit/checkbox'
import { Label } from '../../kit/label'

export function RadioDemo() {
  return (
    // #region example
    <RadioGroup defaultValue="comfortable">
      <View className="flex flex-row items-center gap-3">
        <RadioGroupItem value="default" />
        <Label>Default</Label>
      </View>
      <View className="flex flex-row items-center gap-3">
        <RadioGroupItem value="comfortable" />
        <Label>Comfortable</Label>
      </View>
      <View className="flex flex-row items-center gap-3">
        <RadioGroupItem value="compact" />
        <Label>Compact</Label>
      </View>
    </RadioGroup>
    // #endregion
  )
}

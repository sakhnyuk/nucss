import { View } from '@nucss/nitro-ui'
import { Toggle, ToggleGroup, ToggleGroupItem } from '../../kit/toggle'

export function ToggleDemo() {
  return (
    // #region example
    <View className="flex flex-col gap-4">
      <View className="flex flex-row gap-2">
        <Toggle>Bold</Toggle>
        <Toggle variant="outline" defaultPressed>Italic</Toggle>
      </View>
      <ToggleGroup type="single" variant="outline" defaultValue={['center']}>
        <ToggleGroupItem value="left">Left</ToggleGroupItem>
        <ToggleGroupItem value="center">Center</ToggleGroupItem>
        <ToggleGroupItem value="right">Right</ToggleGroupItem>
      </ToggleGroup>
    </View>
    // #endregion
  )
}

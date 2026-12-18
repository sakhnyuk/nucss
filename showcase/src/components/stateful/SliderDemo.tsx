import { View } from '@nucss/nitro-ui'
import { Slider } from '../../kit/slider'

export function SliderDemo() {
  return (
    // #region example
    <View className="flex flex-col gap-2">
      <Slider defaultValue={33} />
      <Slider defaultValue={70} step={10} className="w-3/4" />
    </View>
    // #endregion
  )
}

import { Text, View } from '@nucss/nitro-ui'
import './fonts.css'

export function Weights() {
  return (
    // #region example
    <View className="inter flex flex-col gap-1">
      <Text className="text-xl font-thin">Thin 100: one variable file</Text>
      <Text className="text-xl font-normal">Regular 400</Text>
      <Text className="text-xl font-[550]">A weight in between, 550</Text>
      <Text className="text-xl font-bold">Bold 700</Text>
      <Text className="text-xl font-black">Black 900</Text>
      <Text className="text-xl italic">Italic, slanted: the family has no italic face</Text>
    </View>
    // #endregion
  )
}

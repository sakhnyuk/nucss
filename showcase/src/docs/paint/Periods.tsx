import { View } from '@nucss/nitro-ui'
import './periods.css'

export function Periods() {
  return (
    // #region example
    <View className="flex flex-col gap-2">
      <View className="dial aspect-square w-48 self-center rounded-full" />
      <View className="hairlines h-12 rounded-lg" />
      <View className="graph h-24 rounded-lg" />
    </View>
    // #endregion
  )
}

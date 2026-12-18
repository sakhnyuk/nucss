import { Text, View } from '@nucss/nitro-ui'
import './layers.css'

export function Layers() {
  return (
    // #region example
    <View className="flex flex-col gap-2">
      <Text className="cascade-a">unlayered beats a layer</Text>
      <Text className="cascade-b">the later layer wins</Text>
      <Text className="cascade-c">!important in the earlier layer wins</Text>
    </View>
    // #endregion
  )
}

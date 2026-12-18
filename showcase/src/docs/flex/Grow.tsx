import { View } from '@nucss/nitro-ui'
import { Tile } from '../Tile'

export function Grow() {
  return (
    // #region example
    <View className="flex flex-row gap-3">
      <Tile className="w-14">01</Tile>
      <Tile className="w-auto grow">02</Tile>
      <Tile className="w-14">03</Tile>
    </View>
    // #endregion
  )
}

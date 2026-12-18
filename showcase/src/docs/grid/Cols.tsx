import { View } from '@nucss/nitro-ui'
import { Tile } from '../Tile'

export function Cols() {
  return (
    // #region example
    <View className="grid grid-cols-3 gap-3">
      <Tile className="w-auto">01</Tile>
      <Tile className="w-auto">02</Tile>
      <Tile className="w-auto">03</Tile>
      <Tile className="w-auto">04</Tile>
      <Tile className="w-auto">05</Tile>
    </View>
    // #endregion
  )
}

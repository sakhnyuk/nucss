import { View } from '@nucss/core'
import { Tile } from '../Tile'

export function Row() {
  return (
    // #region example
    <View className="flex flex-row gap-3">
      <Tile>01</Tile>
      <Tile>02</Tile>
      <Tile>03</Tile>
    </View>
    // #endregion
  )
}

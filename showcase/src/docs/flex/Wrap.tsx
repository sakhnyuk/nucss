import { View } from '@nucss/nitro-ui'
import { Tile } from '../Tile'

export function Wrap() {
  return (
    // #region example
    <View className="flex flex-row flex-wrap gap-3">
      <Tile>01</Tile>
      <Tile>02</Tile>
      <Tile>03</Tile>
      <Tile>04</Tile>
      <Tile>05</Tile>
      <Tile>06</Tile>
      <Tile>07</Tile>
    </View>
    // #endregion
  )
}

import { View } from '@nucss/nitro-ui'
import { Tile } from '../Tile'

export function AutoFill() {
  return (
    // #region example
    <View className="grid grid-cols-[repeat(auto-fill,minmax(72px,1fr))] gap-2">
      <Tile className="w-auto">01</Tile>
      <Tile className="w-auto">02</Tile>
      <Tile className="w-auto">03</Tile>
      <Tile className="w-auto">04</Tile>
      <Tile className="w-auto">05</Tile>
      <Tile className="w-auto">06</Tile>
    </View>
    // #endregion
  )
}

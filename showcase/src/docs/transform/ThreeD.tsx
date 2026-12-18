import { View } from '@nucss/nitro-ui'
import { Tile } from '../Tile'

export function ThreeD() {
  return (
    // #region example
    <View className="flex flex-row justify-around perspective-near">
      <Tile className="rotate-x-45">x</Tile>
      <Tile className="rotate-y-45">y</Tile>
      <Tile className="rotate-x-12 rotate-y-12 rotate-z-12">xyz</Tile>
    </View>
    // #endregion
  )
}

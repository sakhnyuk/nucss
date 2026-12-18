import { View } from '@nucss/nitro-ui'
import { Tile } from '../Tile'

export function Origin() {
  return (
    // #region example
    <View className="flex flex-row justify-around">
      <Tile className="origin-center rotate-45">c</Tile>
      <Tile className="origin-top-left rotate-12">tl</Tile>
      <Tile className="origin-bottom-right -rotate-12">br</Tile>
    </View>
    // #endregion
  )
}

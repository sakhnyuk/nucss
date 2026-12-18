import { View } from '@nucss/nitro-ui'
import { Tile } from '../Tile'

export function TwoD() {
  return (
    // #region example
    <View className="flex flex-row justify-around">
      <Tile className="rotate-12">rot</Tile>
      <Tile className="scale-75">scl</Tile>
      <Tile className="-translate-y-2 translate-x-2">mv</Tile>
      <Tile className="skew-x-12">skw</Tile>
    </View>
    // #endregion
  )
}

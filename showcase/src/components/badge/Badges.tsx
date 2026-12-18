import { View } from '@nucss/nitro-ui'
import { Badge } from '../../kit/badge'

export function Badges() {
  return (
    // #region example
    <View className="flex flex-row flex-wrap gap-2">
      <Badge>Badge</Badge>
      <Badge variant="secondary">Secondary</Badge>
      <Badge variant="destructive">Destructive</Badge>
      <Badge variant="outline">Outline</Badge>
      <Badge className="rounded-full bg-blue-500 px-2.5 text-white">Custom</Badge>
    </View>
    // #endregion
  )
}

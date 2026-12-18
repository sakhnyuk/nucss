import { View } from '@nucss/nitro-ui'
import { Button } from '../../kit/button'

export function Variants() {
  return (
    // #region example
    <View className="flex flex-row flex-wrap gap-2">
      <Button>Default</Button>
      <Button variant="secondary">Secondary</Button>
      <Button variant="outline">Outline</Button>
      <Button variant="ghost">Ghost</Button>
      <Button variant="destructive">Destructive</Button>
      <Button variant="link">Link</Button>
    </View>
    // #endregion
  )
}

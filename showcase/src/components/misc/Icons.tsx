import { View } from '@nucss/nitro-ui'
import { Icon } from '../../kit/icon'

export function Icons() {
  return (
    // #region example
    <View className="flex flex-row items-center gap-4">
      <Icon name="check" />
      <Icon name="x" className="size-5" />
      <Icon name="search" className="size-6 text-muted-foreground" />
      <Icon name="info" className="size-6 text-primary" />
      <Icon name="chevron-right" className="size-6 text-destructive" />
      <Icon name="loader" className="size-6 animate-spin motion-reduce:animate-none" />
    </View>
    // #endregion
  )
}

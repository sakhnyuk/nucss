import { View } from '@nucss/nitro-ui'

export function Fixed() {
  return (
    // #region example
    <View className="h-32 translate-x-0 rounded-lg bg-muted">
      <View className="fixed right-3 bottom-3 size-12 rounded-md bg-pink-500" />
    </View>
    // #endregion
  )
}

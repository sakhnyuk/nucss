import { View } from '@nucss/nitro-ui'

export function Stack() {
  return (
    // #region example
    <View className="rounded-lg bg-muted p-3">
      <View className="h-10 rounded-md bg-sky-500" />
      <View className="mt-3 h-10 w-1/2 rounded-md bg-sky-500" />
      <View className="mt-3 ml-auto h-10 w-24 rounded-md bg-sky-500" />
    </View>
    // #endregion
  )
}

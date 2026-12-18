import { Text, View } from '@nucss/nitro-ui'

export function Inherit() {
  return (
    // #region example
    <View className="text-lg font-semibold text-indigo-600 dark:text-indigo-400">
      <Text>Inherited color, size and weight</Text>
      <Text className="text-sm font-normal">Overridden size and weight</Text>
    </View>
    // #endregion
  )
}

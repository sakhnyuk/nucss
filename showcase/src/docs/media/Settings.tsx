import { Text, View } from '@nucss/nitro-ui'

export function Settings() {
  return (
    // #region example
    <View className="flex flex-col gap-2">
      <Text className="text-sm motion-safe:text-emerald-600 motion-reduce:text-amber-600">motion-safe: green, motion-reduce: amber</Text>
      <Text className="text-sm text-sky-600 dark:text-pink-400">dark: pink, light: sky</Text>
    </View>
    // #endregion
  )
}

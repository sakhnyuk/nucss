import { Text, View } from '@nucss/nitro-ui'

export function Breakpoints() {
  return (
    // #region example
    <View className="flex flex-col gap-2 sm:flex-row">
      <View className="h-10 flex-1 rounded bg-sky-500 sm:bg-emerald-500" />
      <View className="h-10 flex-1 rounded bg-sky-500 sm:bg-emerald-500" />
      <Text className="text-xs text-muted-foreground portrait:block landscape:hidden">portrait</Text>
      <Text className="hidden text-xs text-muted-foreground landscape:block">landscape</Text>
    </View>
    // #endregion
  )
}

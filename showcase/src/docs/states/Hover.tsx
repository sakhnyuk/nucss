import { Text, View } from '@nucss/nitro-ui'

export function Hover() {
  return (
    // #region example
    <View className="flex flex-col gap-3">
      <View className="flex h-14 items-center justify-center rounded-lg bg-indigo-500 transition-colors [&:hover]:bg-indigo-700">
        <Text className="font-medium text-white">[&:hover]:bg-indigo-700</Text>
      </View>
      <View className="group flex flex-row items-center gap-3 rounded-lg border border-border p-3">
        <View className="size-10 rounded-full bg-muted transition-colors group-[&:hover]:bg-indigo-500" />
        <Text className="text-foreground group-[&:hover]:text-indigo-600">Point at the row</Text>
      </View>
    </View>
    // #endregion
  )
}

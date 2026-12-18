import { Text, View } from '@nucss/nitro-ui'

export function Variants() {
  return (
    // #region example
    <View className="flex flex-col gap-2 rounded-lg p-3 ios:bg-sky-500/15 android:bg-emerald-500/15">
      <Text className="font-semibold ios:text-sky-700 android:text-emerald-700">
        This box is blue on iOS and green on Android
      </Text>
      <Text className="text-sm ios:rounded-full android:rounded-sm">ios:rounded-full android:rounded-sm</Text>
    </View>
    // #endregion
  )
}

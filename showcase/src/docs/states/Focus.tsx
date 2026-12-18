import { TextInput, View } from '@nucss/nitro-ui'

export function Focus() {
  return (
    // #region example
    <View className="rounded-xl border-2 border-transparent p-2 focus-within:border-sky-500">
      <TextInput placeholder="Tap to focus" className="h-11 rounded-md border border-input px-3 text-foreground focus:border-sky-500" />
    </View>
    // #endregion
  )
}

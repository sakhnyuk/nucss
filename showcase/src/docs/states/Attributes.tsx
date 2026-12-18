import { View } from '@nucss/nitro-ui'

export function Attributes() {
  return (
    // #region example
    <View className="flex flex-row gap-3">
      <View data-state="open" className="h-10 flex-1 rounded bg-muted data-[state=open]:bg-emerald-500" />
      <View aria-checked className="h-10 flex-1 rounded bg-muted aria-checked:bg-emerald-500" />
      <View data-state="closed" className="h-10 flex-1 rounded bg-muted data-[state=open]:bg-emerald-500" />
    </View>
    // #endregion
  )
}

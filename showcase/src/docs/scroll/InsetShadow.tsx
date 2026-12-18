import { ScrollView, Text, View } from '@nucss/nitro-ui'
import { rows } from './rows'

export function InsetShadow() {
  return (
    // #region example
    <ScrollView isNestedScrollingEnabled className="h-40 rounded-xl bg-amber-100 pb-3 inset-shadow-sm inset-ring-4 inset-ring-amber-500/60">
      {rows.map((row) => (
        <View key={row} className="mx-4 mt-3 border-b border-amber-900/20 pb-2">
          <Text className="text-subheadline text-amber-950">{row}</Text>
        </View>
      ))}
    </ScrollView>
    // #endregion
  )
}

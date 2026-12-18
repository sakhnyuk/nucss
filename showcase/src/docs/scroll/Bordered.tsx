import { ScrollView, Text, View } from '@nucss/nitro-ui'
import { rows } from './rows'

export function Bordered() {
  return (
    // #region example
    <ScrollView isNestedScrollingEnabled className="h-48 border-8 border-indigo-500 bg-card p-3">
      {rows.map((row, i) => (
        <View key={row} className={i === 0 ? 'rounded-md bg-muted px-3 py-2' : 'mt-2 rounded-md bg-muted px-3 py-2'}>
          <Text className="text-subheadline text-foreground">{row}</Text>
        </View>
      ))}
    </ScrollView>
    // #endregion
  )
}

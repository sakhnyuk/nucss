import { ScrollView, Text, View } from '@nucss/nitro-ui'
import { rows } from './rows'

export function Decorated() {
  return (
    // #region example
    <ScrollView
      isNestedScrollingEnabled
      className="h-56 rounded-2xl border-b-8 border-rose-500 bg-linear-to-b from-sky-200 to-indigo-300 pb-3 outline-4 -outline-offset-4 outline-indigo-950/40"
    >
      {rows.map((row) => (
        <View key={row} className="mx-4 mt-3 rounded-lg bg-white/70 px-3 py-2.5">
          <Text className="text-subheadline text-slate-900">{row}</Text>
        </View>
      ))}
    </ScrollView>
    // #endregion
  )
}

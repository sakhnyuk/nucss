import { ScrollView, Text, View } from '@nucss/nitro-ui'

const cards = ['One', 'Two', 'Three', 'Four', 'Five', 'Six']

export function Row() {
  return (
    // #region example
    <ScrollView className="flex flex-row gap-3 overflow-y-hidden rounded-xl bg-muted p-3">
      {cards.map((card) => (
        <View key={card} className="flex h-20 w-40 shrink-0 items-center justify-center rounded-lg bg-card">
          <Text className="text-subheadline font-medium text-foreground">{card}</Text>
        </View>
      ))}
    </ScrollView>
    // #endregion
  )
}

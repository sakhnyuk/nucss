import { Text, View } from '@nucss/nitro-ui'

export function Roles() {
  return (
    // #region example
    <View className="flex flex-col gap-1">
      <Text className="text-large-title">Large title</Text>
      <Text className="text-headline">Headline</Text>
      <Text className="text-body">Body</Text>
      <Text className="text-footnote text-muted-foreground">Footnote</Text>
      <Text className="text-caption">Caption</Text>
    </View>
    // #endregion
  )
}

import { Text, View } from '@nucss/nitro-ui'
import { Separator } from '../../kit/separator'

export function Separators() {
  return (
    // #region example
    <View>
      <View className="space-y-1">
        <Text className="text-sm leading-none font-medium">Radix Primitives</Text>
        <Text className="text-sm text-muted-foreground">An open-source UI component library.</Text>
      </View>
      <Separator className="my-4" />
      <View className="flex h-5 flex-row items-center gap-4">
        <Text className="text-sm">Blog</Text>
        <Separator orientation="vertical" />
        <Text className="text-sm">Docs</Text>
        <Separator orientation="vertical" />
        <Text className="text-sm">Source</Text>
      </View>
    </View>
    // #endregion
  )
}

import { Text, View } from '@nucss/nitro-ui'
import { Button } from '../../kit/button'

/** The same content three times: only the classes around it differ. */
function Sample({ title }: { title: string }) {
  return (
    <View className="flex flex-col gap-2 rounded-lg border border-border bg-card p-3">
      <Text className="font-mono text-footnote text-card-foreground">{title}</Text>
      <View className="flex flex-row gap-2">
        <Button size="sm">Primary</Button>
        <Button size="sm" variant="outline">Outline</Button>
      </View>
    </View>
  )
}

export function Island() {
  return (
    <View className="flex flex-col gap-3">
      <Sample title="the app's theme" />
      <View className="light theme-blue flex flex-col gap-3 rounded-xl bg-background p-3 text-foreground">
        <Sample title="light theme-blue" />
        <View className="dark theme-rose flex flex-col gap-3 rounded-lg bg-background p-3 text-foreground">
          <Sample title="dark theme-rose" />
        </View>
      </View>
    </View>
  )
}

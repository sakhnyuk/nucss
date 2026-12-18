import { Text, View } from '@nucss/nitro-ui'
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '../../kit/accordion'
import { Icon } from '../../kit/icon'

export function CollapsibleDemo() {
  return (
    // #region example
    <Collapsible className="flex flex-col gap-2">
      <View className="flex flex-row items-center justify-between">
        <Text className="text-sm font-semibold">@peduarte starred 3 repositories</Text>
        <CollapsibleTrigger className="flex size-11 items-center justify-center rounded-md active:bg-accent">
          <Icon name="chevron-down" />
        </CollapsibleTrigger>
      </View>
      <View className="rounded-md border border-border px-4 py-3">
        <Text className="font-mono text-sm">@radix-ui/primitives</Text>
      </View>
      <CollapsibleContent className="flex flex-col gap-2">
        <View className="rounded-md border border-border px-4 py-3">
          <Text className="font-mono text-sm">@radix-ui/colors</Text>
        </View>
        <View className="rounded-md border border-border px-4 py-3">
          <Text className="font-mono text-sm">@stitches/react</Text>
        </View>
      </CollapsibleContent>
    </Collapsible>
    // #endregion
  )
}

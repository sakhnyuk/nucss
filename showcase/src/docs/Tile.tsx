// The filled boxes the layout examples lay out: a number on a colored square.
import { Text, View } from '@nucss/nitro-ui'
import { cn } from '../kit/cn'

export function Tile({ children, className }: { children: string; className?: string }) {
  return (
    <View className={cn('flex size-14 items-center justify-center rounded-lg bg-violet-500', className)}>
      <Text className="text-sm font-semibold text-white">{children}</Text>
    </View>
  )
}

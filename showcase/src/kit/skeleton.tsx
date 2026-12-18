// shadcn/ui's Skeleton: a placeholder that pulses (Tailwind's `animate-pulse`, a CSS animation).
import { View, type ViewProps } from '@nucss/nitro-ui'
import { cn } from './cn'

export function Skeleton({ className, ...props }: ViewProps) {
  return <View className={cn('animate-pulse rounded-md bg-accent motion-reduce:animate-none', className)} {...props} />
}

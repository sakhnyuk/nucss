// shadcn/ui's Progress. The indicator's width is the value, as an inline layout value (`layout` is the inline style);
// shadcn moves it with an inline `transform`.
import { View, type ViewProps } from '@nucss/nitro-ui'
import { cn } from './cn'

export function Progress({ className, value = 0, ...props }: ViewProps & { value?: number }) {
  const clamped = Math.max(0, Math.min(100, value))
  return (
    <View
      aria-valuenow={clamped}
      className={cn('relative h-2 w-full overflow-hidden rounded-full bg-primary/20', className)}
      {...props}
    >
      <View className="h-full bg-primary" layout={{ width: `${clamped}%` }} />
    </View>
  )
}

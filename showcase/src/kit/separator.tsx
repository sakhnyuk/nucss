// shadcn/ui's Separator: a hairline, across or down.
import { View, type ViewProps } from '@nucss/nitro-ui'
import { cn } from './cn'

export function Separator({ className, orientation = 'horizontal', ...props }: ViewProps & { orientation?: 'horizontal' | 'vertical' }) {
  return (
    <View
      data-orientation={orientation}
      className={cn('shrink-0 bg-border', orientation === 'horizontal' ? 'h-px w-full' : 'w-px self-stretch', className)}
      {...props}
    />
  )
}

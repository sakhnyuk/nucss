// shadcn/ui's Badge.
import { Text, View, type ViewProps } from '@nucss/nitro-ui'
import { cva, type VariantProps } from 'class-variance-authority'
import { cn } from './cn'

export const badgeVariants = cva(
  'flex w-fit flex-row shrink-0 items-center justify-center gap-1 self-start overflow-hidden rounded-md border px-2 py-0.5 text-xs font-medium whitespace-nowrap',
  {
    variants: {
      variant: {
        default: 'border-transparent bg-primary text-primary-foreground',
        secondary: 'border-transparent bg-secondary text-secondary-foreground',
        destructive: 'border-transparent bg-destructive text-white dark:bg-destructive/60',
        outline: 'border-border text-foreground',
      },
    },
    defaultVariants: { variant: 'default' },
  },
)

export function Badge({ className, variant, children, ...props }: ViewProps & VariantProps<typeof badgeVariants>) {
  return (
    <View className={cn(badgeVariants({ variant }), className)} {...props}>
      {typeof children === 'string' ? <Text>{children}</Text> : children}
    </View>
  )
}

// shadcn/ui's Alert: a grid whose first column appears when the alert has an icon (`has-[>.kit-icon]:`, :has() as
// written; shadcn's own selector is `has-[>svg]`, and the kit's icon is a view with the class `kit-icon`). The icon
// takes the alert's text color (`currentColor`), the destructive one's too.
import { Text, View, type TextProps, type ViewProps } from '@nucss/nitro-ui'
import { cva, type VariantProps } from 'class-variance-authority'
import { cn } from './cn'

const alertVariants = cva(
  'relative grid w-full grid-cols-[0_1fr] items-start gap-y-0.5 rounded-lg border border-border px-4 py-3 text-sm has-[>.kit-icon]:grid-cols-[calc(var(--spacing)*4)_1fr] has-[>.kit-icon]:gap-x-3',
  {
    variants: {
      variant: {
        default: 'bg-card text-card-foreground',
        destructive: 'bg-card text-destructive',
      },
    },
    defaultVariants: { variant: 'default' },
  },
)

export function Alert({ className, variant, ...props }: ViewProps & VariantProps<typeof alertVariants>) {
  return <View className={cn(alertVariants({ variant }), className)} {...props} />
}

export function AlertTitle({ className, ...props }: TextProps) {
  return <Text className={cn('col-start-2 min-h-4 font-medium tracking-tight', className)} {...props} />
}

export function AlertDescription({ className, ...props }: TextProps) {
  return <Text className={cn('col-start-2 text-sm text-muted-foreground', className)} {...props} />
}

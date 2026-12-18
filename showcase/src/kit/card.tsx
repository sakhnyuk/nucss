// shadcn/ui's Card and its parts.
import { Text, View, type TextProps, type ViewProps } from '@nucss/nitro-ui'
import { cn } from './cn'

export function Card({ className, ...props }: ViewProps) {
  return <View className={cn('flex flex-col gap-6 rounded-xl border border-border bg-card py-6 text-card-foreground shadow-sm', className)} {...props} />
}

export function CardHeader({ className, ...props }: ViewProps) {
  return <View className={cn('flex flex-col gap-1.5 px-6', className)} {...props} />
}

export function CardTitle({ className, ...props }: TextProps) {
  return <Text className={cn('leading-none font-semibold', className)} {...props} />
}

export function CardDescription({ className, ...props }: TextProps) {
  return <Text className={cn('text-sm text-muted-foreground', className)} {...props} />
}

export function CardContent({ className, ...props }: ViewProps) {
  return <View className={cn('px-6', className)} {...props} />
}

export function CardFooter({ className, ...props }: ViewProps) {
  return <View className={cn('flex flex-row items-center px-6', className)} {...props} />
}

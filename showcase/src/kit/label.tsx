// shadcn/ui's Label: the text of a field.
import { Text, type TextProps } from '@nucss/nitro-ui'
import { cn } from './cn'

export function Label({ className, ...props }: TextProps) {
  return <Text className={cn('text-sm leading-none font-medium', className)} {...props} />
}

// A one-color icon (Lucide's, src/assets/kit) in the color of its text, as an inline SVG with `currentColor` is on
// the web: a box painted `bg-current` through the icon's SVG as a mask (`.icon-<name>` in icons.css names the file).
// Its size and color are classes (`size-5`, `text-muted-foreground`); without a color class it takes its parent's.
import { View } from '@nucss/nitro-ui'
import { cn } from './cn'

export type IconName =
  | 'check'
  | 'chevron-down'
  | 'chevron-right'
  | 'circle-alert'
  | 'circle-check'
  | 'info'
  | 'loader'
  | 'mail'
  | 'minus'
  | 'moon'
  | 'plus'
  | 'search'
  | 'sun'
  | 'x'

export function Icon({ name, className }: { name: IconName; className?: string }) {
  return <View className={cn('kit-icon size-4 shrink-0 bg-current mask-contain mask-center mask-no-repeat', `icon-${name}`, className)} />
}

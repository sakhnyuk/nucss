// The blocks' one-color icons (icons.css), drawn as the kit's Icon is: a box painted `bg-current` through the icon's SVG
// as a mask, so an icon has the color of its text. Its size and color are classes (`size-5`, `text-muted-foreground`).
import { View } from '@nucss/core'
import { cn } from '../../kit/cn'

export type BlockIconName =
  | 'archive'
  | 'code'
  | 'file-text'
  | 'forward'
  | 'inbox'
  | 'paperclip'
  | 'reply'
  | 'send'
  | 'square-pen'
  | 'star'
  | 'tag'
  | 'trash-2'

export function BlockIcon({ name, className }: { name: BlockIconName; className?: string }) {
  return <View className={cn('size-4 shrink-0 bg-current mask-contain mask-center mask-no-repeat', `block-icon-${name}`, className)} />
}

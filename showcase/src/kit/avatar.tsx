// shadcn/ui's Avatar: a picture in a circle, or initials when there is none.
import type { ImageLoader } from 'nitro-ui-renderer/hybrids'
import { Image, Text, View, type ViewProps } from '@nucss/nitro-ui'
import { cn } from './cn'

export function Avatar({ className, image, fallback, ...props }: ViewProps & { image?: ImageLoader; fallback: string }) {
  return (
    <View className={cn('relative flex size-10 shrink-0 overflow-hidden rounded-full', className)} {...props}>
      {image === undefined ? (
        <View className="flex size-full items-center justify-center rounded-full bg-muted">
          <Text className="text-sm font-medium text-muted-foreground">{fallback}</Text>
        </View>
      ) : (
        <Image image={image} resizeMode="cover" className="aspect-square size-full" />
      )}
    </View>
  )
}

import { View } from '@nucss/nitro-ui'
import { Skeleton } from '../../kit/skeleton'

export function Skeletons() {
  return (
    // #region example
    <View className="flex flex-row items-center gap-4">
      <Skeleton className="size-12 rounded-full" />
      <View className="flex flex-1 flex-col gap-2">
        <Skeleton className="h-4 w-full" />
        <Skeleton className="h-4 w-3/4" />
      </View>
    </View>
    // #endregion
  )
}

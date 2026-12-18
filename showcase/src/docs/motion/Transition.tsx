import { Text, View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Pressable } from '../../kit/pressable'
import { cn } from '../../kit/cn'

export function Transition() {
  const [on, setOn] = useState(false)
  return (
    // #region example
    <Pressable onPress={() => setOn((v) => !v)} className="flex flex-col gap-2">
      <View
        className={cn(
          'h-12 rounded-md transition-all duration-500 ease-out',
          on ? 'w-full rounded-3xl bg-pink-500' : 'w-16 bg-indigo-500',
        )}
      />
      <Text className="text-xs text-muted-foreground">Tap: transition-all duration-500</Text>
    </Pressable>
    // #endregion
  )
}

import { Text, View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { cn } from '../../kit/cn'
import { Pressable } from '../../kit/pressable'
import { Chips } from '../../shell/doc'

export function PointerEvents() {
  const [events, setEvents] = useState<'auto' | 'none'>('auto')
  const [count, setCount] = useState(0)
  return (
    <View className="flex flex-col gap-3">
      <Chips label="the layer's pointer-events" options={['auto', 'none'] as const} value={events} onChange={setEvents} />
      {/* #region example */}
      <View className="relative">
        <Pressable onPress={() => setCount((n) => n + 1)} className="flex h-14 items-center justify-center rounded-lg bg-indigo-500 active:bg-indigo-700">
          <Text className="font-medium text-white">{`Pressed ${count} times`}</Text>
        </Pressable>
        <View className={cn('absolute inset-0 rounded-lg border-2 border-dashed border-pink-500', events === 'none' && 'pointer-events-none')} />
      </View>
      {/* #endregion */}
    </View>
  )
}

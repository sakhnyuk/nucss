import { Text, View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Chips } from '../../shell/doc'

export function Sizing() {
  const [sizing, setSizing] = useState<'box-border' | 'box-content'>('box-border')
  return (
    <View className="flex flex-col gap-3">
      <Chips options={['box-border', 'box-content'] as const} value={sizing} onChange={setSizing} />
      {/* #region example */}
      <View className={`${sizing} w-40 border-4 border-indigo-500 bg-indigo-500/20 p-4`}>
        <Text className="text-xs">w-40 p-4 border-4</Text>
      </View>
      {/* #endregion */}
    </View>
  )
}

import { View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { cn } from '../../kit/cn'
import { Chips } from '../../shell/doc'
import { Tile } from '../Tile'

export function Visibility() {
  const [visibility, setVisibility] = useState<'visible' | 'invisible'>('visible')
  return (
    <View className="flex flex-col gap-3">
      <Chips label="the dashed box" options={['visible', 'invisible'] as const} value={visibility} onChange={setVisibility} />
      {/* #region example */}
      <View className="flex flex-row gap-3">
        <Tile>01</Tile>
        <View className={cn('flex flex-row gap-3 rounded-lg border border-dashed border-border p-2', visibility === 'invisible' && 'invisible')}>
          <Tile>02</Tile>
          <Tile className="visible bg-pink-500">03</Tile>
        </View>
      </View>
      {/* #endregion */}
    </View>
  )
}

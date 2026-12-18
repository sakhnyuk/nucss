import { View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { cn } from '../../kit/cn'
import { Chips } from '../../shell/doc'
import { Tile } from '../Tile'

export function ZIndex() {
  const [front, setFront] = useState<'none' | '01' | '02'>('none')
  return (
    <View className="flex flex-col gap-3">
      <Chips label="z-10 on" options={['none', '01', '02'] as const} value={front} onChange={setFront} />
      {/* #region example */}
      <View className="flex flex-row">
        <Tile className={cn(front === '01' && 'z-10')}>01</Tile>
        <Tile className={cn('-ml-6 bg-pink-500', front === '02' && 'z-10')}>02</Tile>
        <Tile className="-ml-6 bg-sky-500">03</Tile>
      </View>
      {/* #endregion */}
    </View>
  )
}

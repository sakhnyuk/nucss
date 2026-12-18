import { View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Chips } from '../../shell/doc'
import { Tile } from '../Tile'

export function Contents() {
  const [display, setDisplay] = useState<'flex' | 'contents'>('flex')
  return (
    <View className="flex flex-col gap-3">
      <Chips label="the pink pair's wrapper" options={['flex', 'contents'] as const} value={display} onChange={setDisplay} />
      {/* #region example */}
      <View className="flex flex-row gap-3">
        <Tile>01</Tile>
        <View className={display === 'contents' ? 'contents' : 'flex flex-col gap-1'}>
          <Tile className="bg-pink-500">02</Tile>
          <Tile className="bg-pink-500">03</Tile>
        </View>
      </View>
      {/* #endregion */}
    </View>
  )
}

import { View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Button } from '../../kit/button'
import { cn } from '../../kit/cn'
import { Tile } from '../Tile'

export function Hidden() {
  const [hidden, setHidden] = useState(false)
  return (
    <View className="flex flex-col gap-3">
      <Button variant="outline" size="sm" className="self-start" onPress={() => setHidden((h) => !h)}>
        {hidden ? 'Show 02' : 'Hide 02'}
      </Button>
      {/* #region example */}
      <View className="flex flex-row gap-3">
        <Tile>01</Tile>
        <Tile className={cn(hidden && 'hidden')}>02</Tile>
        <Tile>03</Tile>
      </View>
      {/* #endregion */}
    </View>
  )
}

// Page 1: the first demo, kept as it was (css/01-overview.css).
import { Text, View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Button } from '../ui'

export function OverviewPage() {
  const [roomy, setRoomy] = useState(false)
  const [badge, setBadge] = useState(false)
  return (
    <View className={roomy ? 'demo roomy' : 'demo'}>
      <Text className="caption">Grid, gap from var(--gap)</Text>
      <View className="tiles">
        <View className="tile fill-blue" />
        <View className="tile wide fill-blue" />
        <View className="tile fill-blue" />
        <View className="tile fill-blue" />
        <View className="tile fill-blue" />
      </View>
      <Button title={roomy ? 'Compact (class off)' : 'Roomy (class on)'} onTap={() => setRoomy((r) => !r)} />

      <Text className="caption">calc(50% - var(--gap) / 2)</Text>
      <View className="split">
        <View className="half fill-soft" />
        <View className="half fill-soft" />
      </View>

      <Text className="caption">:nth-child(odd), :last-child</Text>
      <View className="list">
        {[1, 2, 3, 4, 5].map((i) => (
          <View key={String(i)} className="row fill-soft">
            <Text>Row {String(i)}</Text>
          </View>
        ))}
      </View>

      <Text className="caption">:has(.badge)</Text>
      <View className="card fill-soft">
        <Text>A card</Text>
        {badge ? <View className="badge fill-blue" /> : null}
      </View>
      <Button title={badge ? 'Remove badge' : 'Add badge'} onTap={() => setBadge((b) => !b)} />
    </View>
  )
}

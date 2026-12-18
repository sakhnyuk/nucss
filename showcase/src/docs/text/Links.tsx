import { useState } from 'react'
import { Text, View } from '@nucss/nitro-ui'

export function Links() {
  const [pressed, setPressed] = useState('nothing yet')
  return (
    <View className="gap-2">
      <Text className="text-sm text-muted-foreground">
        I accept the{' '}
        <Text className="font-semibold text-primary underline active:opacity-50" onPress={() => setPressed('terms of service')}>
          terms of service
        </Text>{' '}
        and the{' '}
        <Text className="font-semibold text-primary underline active:opacity-50" onPress={() => setPressed('privacy policy')}>
          privacy policy
        </Text>
        .
      </Text>
      <Text className="text-sm text-foreground">Pressed: {pressed}</Text>
    </View>
  )
}

import { useState } from 'react'
import { Text, View } from '@nucss/nitro-ui'
import { Pressable } from '../../kit/pressable'

// Who gets a press: the innermost text with a handler under the finger; the text itself for the rest of its box;
// the card around it for what is outside the text.
export function Targets() {
  const [count, setCount] = useState({ card: 0, text: 0, link: 0 })
  const press = (what: keyof typeof count) => setCount((c) => ({ ...c, [what]: c[what] + 1 }))
  return (
    <View className="gap-2">
      <Pressable className="rounded-lg border border-border p-4" onPress={() => press('card')}>
        <Text className="text-sm text-foreground" onPress={() => press('text')}>
          A card, a text in it, and{' '}
          <Text className="font-semibold text-primary underline active:opacity-50" onPress={() => press('link')}>
            a link
          </Text>{' '}
          in the text.
        </Text>
      </Pressable>
      <Text className="text-sm text-muted-foreground">
        card {count.card} · text {count.text} · link {count.link}
      </Text>
    </View>
  )
}

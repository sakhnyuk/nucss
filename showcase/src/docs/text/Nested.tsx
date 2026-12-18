import { Text } from '@nucss/nitro-ui'

export function Nested() {
  return (
    <Text className="text-base text-foreground">
      A link with{' '}
      <Text className="text-primary underline">
        a <Text className="font-bold">bold</Text> and an <Text className="italic">italic</Text> word
      </Text>{' '}
      inside it: the inner texts inherit its color, and its underline runs under them.
    </Text>
  )
}

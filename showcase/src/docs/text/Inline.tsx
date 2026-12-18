import { Text } from '@nucss/nitro-ui'

export function Inline() {
  return (
    <Text className="text-base text-foreground">
      One paragraph: a <Text className="font-bold">bold</Text> word, an{' '}
      <Text className="italic text-muted-foreground">italic muted</Text> one, a{' '}
      <Text className="text-primary underline">colored underlined</Text> one, and{' '}
      <Text className="bg-accent text-accent-foreground">a marked one</Text>. Lines break as in any text.
    </Text>
  )
}

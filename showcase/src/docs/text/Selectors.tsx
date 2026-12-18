import { Text } from '@nucss/nitro-ui'

// Tailwind's arbitrary variants are selectors: a nested text is an element named `Text`.
export function Selectors() {
  return (
    <Text className="text-base text-foreground [&>Text]:font-semibold [&>Text:first-child]:text-primary [&>Text[data-tone=warn]]:text-destructive">
      <Text>First</Text>, <Text>second</Text>, <Text data-tone="warn">a warning</Text>, plain.
    </Text>
  )
}

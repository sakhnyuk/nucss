import type { ReactNode } from 'react'
import { Text } from '@nucss/nitro-ui'

// A nested text may come from any component, as in React Native.
function Strong({ children }: { children: ReactNode }) {
  return <Text className="font-bold text-foreground">{children}</Text>
}

// A component inside a text renders texts, not bare strings: the space between the two is a text too.
function Price({ value }: { value: number }) {
  return (
    <>
      <Text className="text-muted-foreground line-through">${value}</Text>
      <Text> </Text>
      <Strong>${Math.round(value * 0.8)}</Strong>
    </>
  )
}

export function Components() {
  return (
    <Text className="text-base text-muted-foreground">
      Today: <Price value={50} /> for <Strong>two</Strong> seats.
    </Text>
  )
}

import { Text, View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Button, buttonVariants } from '../kit/button'
import buttonSource from '../kit/button.tsx?source'
import { ApiTable, Chips, Code, Example, Lead, Section, Support } from '../shell/doc'
import { Screen } from '../shell/Screen'
import { Disabled } from './button/Disabled'
import disabledCode from './button/Disabled.tsx?source'
import { Variants } from './button/Variants'
import variantsCode from './button/Variants.tsx?source'
import { WithIcon } from './button/WithIcon'
import withIconCode from './button/WithIcon.tsx?source'

const variants = ['default', 'secondary', 'outline', 'ghost', 'destructive', 'link'] as const
const sizes = ['default', 'sm', 'lg', 'icon'] as const

export function ButtonPage() {
  const [variant, setVariant] = useState<(typeof variants)[number]>('default')
  const [size, setSize] = useState<(typeof sizes)[number]>('default')
  const [count, setCount] = useState(0)
  return (
    <Screen>
      <Lead>Displays a button. shadcn/ui's variants and classes, with active: for presses (a touch screen has no hover) and a 44 pt tall default for the finger.</Lead>
      <Support ios="yes" android="yes" note="Pressed state: active:. disabled: the button is a control as a <button> is (:disabled), and takes no presses." />
      <Example
        code={`<Button variant="${variant}" size="${size}">${size === 'icon' ? '+' : 'Button'}</Button>`}
        controls={
          <>
            <Chips label="variant" options={variants} value={variant} onChange={setVariant} />
            <Chips label="size" options={sizes} value={size} onChange={setSize} />
          </>
        }
        previewClassName="items-center gap-3"
      >
        <Button variant={variant} size={size} onPress={() => setCount((c) => c + 1)}>
          {size === 'icon' ? '+' : 'Button'}
        </Button>
        <Text className="text-xs text-muted-foreground">{`Pressed ${count} times`}</Text>
      </Example>
      <Section title="Variants">
        <Example code={variantsCode}>
          <Variants />
        </Example>
      </Section>
      <Section title="With an icon">
        <Example code={withIconCode}>
          <WithIcon />
        </Example>
      </Section>
      <Section title="Disabled">
        <Example code={disabledCode} previewClassName="items-start">
          <Disabled />
        </Example>
      </Section>
      <Section title="API">
        <ApiTable
          rows={[
            ['variant', variants.join(' | '), 'default'],
            ['size', sizes.join(' | '), 'default'],
            ['onPress', '() => void', ''],
            ['disabled', 'boolean', 'false'],
            ['className', 'string', ''],
          ]}
        />
        <View className="flex flex-col gap-2">
          <Text className="text-xs text-muted-foreground">buttonVariants() gives the classes, for a link or a view styled as a button:</Text>
          <Code>{buttonVariants({ variant: 'outline', size: 'sm' })}</Code>
        </View>
      </Section>
      <Section title="Source">
        <Code>{buttonSource}</Code>
      </Section>
    </Screen>
  )
}

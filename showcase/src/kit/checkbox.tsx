// shadcn/ui's Checkbox and RadioGroup. The box draws its state from its attribute (`data-state="checked"`); the
// check mark is rendered only while checked, as Radix's Indicator does.
import { View } from '@nucss/nitro-ui'
import { createContext, useContext, type ReactNode } from 'react'
import { cn } from './cn'
import { Icon } from './icon'
import { Pressable } from './pressable'
import { useControllable } from './state'

export function Checkbox({
  checked,
  defaultChecked = false,
  onCheckedChange,
  disabled,
  invalid,
  className,
}: {
  checked?: boolean
  defaultChecked?: boolean
  onCheckedChange?: (checked: boolean) => void
  disabled?: boolean
  invalid?: boolean
  className?: string
}) {
  const [on, setOn] = useControllable(checked, defaultChecked, onCheckedChange)
  return (
    // A 44 pt touch area (Apple's HIG) around the 20 pt box, which keeps its place in a row (-m-3).
    <Pressable
      disabled={disabled}
      onPress={() => setOn(!on)}
      aria-checked={on}
      aria-invalid={invalid === true ? true : undefined}
      data-state={on ? 'checked' : 'unchecked'}
      className={cn('peer group -m-3 flex size-11 shrink-0 items-center justify-center disabled:opacity-50', className)}
    >
      <View
        data-state={on ? 'checked' : 'unchecked'}
        className="flex size-5 items-center justify-center rounded-[4px] border border-input shadow-xs transition-[background-color,border-color,scale] duration-150 ease-out group-active:scale-90 group-aria-invalid:border-destructive data-[state=checked]:border-primary data-[state=checked]:bg-primary data-[state=checked]:text-primary-foreground dark:bg-input/30"
      >
        {/* Always there, shown by the state: fast taps reverse the transition instead of remounting the mark. */}
        <Icon name="check" className="size-3.5 transition-[opacity,scale] duration-150 ease-out group-data-[state=unchecked]:scale-50 group-data-[state=unchecked]:opacity-0" />
      </View>
    </Pressable>
  )
}

const RadioContext = createContext<{ value: string; select(value: string): void; disabled?: boolean } | undefined>(undefined)

export function RadioGroup({
  value,
  defaultValue = '',
  onValueChange,
  disabled,
  className,
  children,
}: {
  value?: string
  defaultValue?: string
  onValueChange?: (value: string) => void
  disabled?: boolean
  className?: string
  children: ReactNode
}) {
  const [current, select] = useControllable(value, defaultValue, onValueChange)
  return (
    <RadioContext.Provider value={{ value: current, select, disabled }}>
      <View className={cn('flex flex-col gap-3', className)}>{children}</View>
    </RadioContext.Provider>
  )
}

export function RadioGroupItem({ value, className }: { value: string; className?: string }) {
  const group = useContext(RadioContext)
  if (group === undefined) throw new Error('RadioGroupItem outside RadioGroup')
  const on = group.value === value
  return (
    <Pressable
      disabled={group.disabled}
      onPress={() => group.select(value)}
      aria-checked={on}
      data-state={on ? 'checked' : 'unchecked'}
      className={cn('group -m-3 flex size-11 shrink-0 items-center justify-center disabled:opacity-50', className)}
    >
      <View
        data-state={on ? 'checked' : 'unchecked'}
        className="flex aspect-square size-5 items-center justify-center rounded-full border border-input shadow-xs transition-[border-color,scale] duration-150 ease-out group-active:scale-90 data-[state=checked]:border-primary dark:bg-input/30"
      >
        <View className="size-2.5 rounded-full bg-primary transition-[opacity,scale] duration-150 ease-out group-data-[state=unchecked]:scale-50 group-data-[state=unchecked]:opacity-0" />
      </View>
    </Pressable>
  )
}

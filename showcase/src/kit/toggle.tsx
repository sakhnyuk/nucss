// shadcn/ui's Toggle and ToggleGroup: on / off as `data-state="on"`, drawn by CSS (`data-[state=on]:bg-accent`).
import { Text, View } from '@nucss/nitro-ui'
import { cva, type VariantProps } from 'class-variance-authority'
import { createContext, useContext, type ReactNode } from 'react'
import { cn } from './cn'
import { Pressable } from './pressable'
import { useControllable } from './state'

export const toggleVariants = cva(
  'flex flex-row items-center justify-center gap-2 rounded-md text-sm font-medium whitespace-nowrap text-foreground transition-[background-color,color,opacity,scale] duration-150 ease-out active:scale-[0.97] active:duration-75 disabled:pointer-events-none disabled:opacity-50 data-[state=on]:bg-accent data-[state=on]:text-accent-foreground',
  {
    variants: {
      variant: {
        default: 'bg-transparent',
        outline: 'border border-input bg-transparent shadow-xs',
      },
      size: {
        default: 'h-11 min-w-11 px-3',
        sm: 'h-9 min-w-9 px-2',
        lg: 'h-12 min-w-12 px-3',
      },
    },
    defaultVariants: { variant: 'default', size: 'default' },
  },
)

type ToggleVariants = VariantProps<typeof toggleVariants>

function label(children: ReactNode) {
  return typeof children === 'string' ? <Text>{children}</Text> : children
}

export function Toggle({
  pressed,
  defaultPressed = false,
  onPressedChange,
  disabled,
  variant,
  size,
  className,
  children,
}: ToggleVariants & {
  pressed?: boolean
  defaultPressed?: boolean
  onPressedChange?: (pressed: boolean) => void
  disabled?: boolean
  className?: string
  children: ReactNode
}) {
  const [on, setOn] = useControllable(pressed, defaultPressed, onPressedChange)
  return (
    <Pressable
      disabled={disabled}
      onPress={() => setOn(!on)}
      aria-pressed={on}
      data-state={on ? 'on' : 'off'}
      className={cn(toggleVariants({ variant, size }), className)}
    >
      {label(children)}
    </Pressable>
  )
}

const GroupContext = createContext<(ToggleVariants & { value: string[]; toggle(item: string): void }) | undefined>(undefined)

/** Several toggles in a row: `type="single"` keeps at most one on, `"multiple"` any number. */
export function ToggleGroup({
  type,
  value,
  defaultValue = [],
  onValueChange,
  variant,
  size,
  className,
  children,
}: ToggleVariants & {
  type: 'single' | 'multiple'
  value?: string[]
  defaultValue?: string[]
  onValueChange?: (value: string[]) => void
  className?: string
  children: ReactNode
}) {
  const [current, set] = useControllable(value, defaultValue, onValueChange)
  const toggle = (item: string) => {
    const on = current.includes(item)
    if (type === 'single') set(on ? [] : [item])
    else set(on ? current.filter((v) => v !== item) : [...current, item])
  }
  return (
    <GroupContext.Provider value={{ value: current, toggle, variant, size }}>
      <View data-variant={variant ?? 'default'} className={cn('flex w-fit flex-row items-center rounded-md', variant === 'outline' && 'shadow-xs', className)}>
        {children}
      </View>
    </GroupContext.Provider>
  )
}

export function ToggleGroupItem({ value, className, children }: { value: string; className?: string; children: ReactNode }) {
  const group = useContext(GroupContext)
  if (group === undefined) throw new Error('ToggleGroupItem outside ToggleGroup')
  const on = group.value.includes(value)
  return (
    <Pressable
      onPress={() => group.toggle(value)}
      aria-pressed={on}
      data-state={on ? 'on' : 'off'}
      className={cn(
        toggleVariants({ variant: group.variant, size: group.size }),
        'min-w-0 flex-1 shrink-0 rounded-none shadow-none first:rounded-l-md last:rounded-r-md active:scale-100 active:opacity-60',
        group.variant === 'outline' && 'border-l-0 first:border-l',
        className,
      )}
    >
      {label(children)}
    </Pressable>
  )
}

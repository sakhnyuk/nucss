// shadcn/ui's Switch: the state is an attribute (`data-state="checked"`), and CSS draws both states from it
// (`data-[state=checked]:bg-primary`, the thumb's `translate-x`), with a transition. Sized for a finger: a 28 pt tall
// track inside a 44 pt tall pressable area.
import { View } from '@nucss/nitro-ui'
import { cn } from './cn'
import { Pressable } from './pressable'
import { useControllable } from './state'

export function Switch({
  checked,
  defaultChecked = false,
  onCheckedChange,
  disabled,
  className,
}: {
  checked?: boolean
  defaultChecked?: boolean
  onCheckedChange?: (checked: boolean) => void
  disabled?: boolean
  className?: string
}) {
  const [on, setOn] = useControllable(checked, defaultChecked, onCheckedChange)
  const state = on ? 'checked' : 'unchecked'
  return (
    <Pressable
      disabled={disabled}
      onPress={() => setOn(!on)}
      aria-checked={on}
      data-state={state}
      className={cn(
        'peer group flex h-7 w-12 shrink-0 flex-row items-center rounded-full border border-transparent p-0.5 shadow-xs transition-[background-color,opacity] duration-200 ease-out disabled:pointer-events-none disabled:opacity-50 data-[state=checked]:bg-primary data-[state=unchecked]:bg-input dark:data-[state=unchecked]:bg-input/80',
        className,
      )}
    >
      <View
        data-state={state}
        className="size-6 rounded-full bg-background shadow-sm transition-[translate,scale] duration-200 ease-[cubic-bezier(0.23,1,0.32,1)] group-active:scale-x-[1.15] data-[state=checked]:origin-right data-[state=unchecked]:origin-left data-[state=checked]:translate-x-5 data-[state=unchecked]:translate-x-0 dark:data-[state=checked]:bg-primary-foreground dark:data-[state=unchecked]:bg-foreground"
      />
    </Pressable>
  )
}

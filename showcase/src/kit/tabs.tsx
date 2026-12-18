// shadcn/ui's Tabs: a segmented list of triggers, the active one marked `data-state="active"`, and the content of
// the active tab (only it is rendered, as Radix's TabsContent does without forceMount).
import { Text, View, type ViewProps } from '@nucss/nitro-ui'
import { createContext, useContext, type ReactNode } from 'react'
import { cn } from './cn'
import { Pressable } from './pressable'
import { useControllable } from './state'

const TabsContext = createContext<{ value: string; select(value: string): void } | undefined>(undefined)

function useTabs() {
  const tabs = useContext(TabsContext)
  if (tabs === undefined) throw new Error('a Tabs part outside Tabs')
  return tabs
}

export function Tabs({
  value,
  defaultValue,
  onValueChange,
  className,
  children,
}: {
  value?: string
  defaultValue: string
  onValueChange?: (value: string) => void
  className?: string
  children: ReactNode
}) {
  const [current, select] = useControllable(value, defaultValue, onValueChange)
  return (
    <TabsContext.Provider value={{ value: current, select }}>
      <View className={cn('flex flex-col gap-2', className)}>{children}</View>
    </TabsContext.Provider>
  )
}

export function TabsList({ className, ...props }: ViewProps) {
  return <View className={cn('flex h-11 w-full flex-row items-center justify-center rounded-lg bg-muted p-[3px] text-muted-foreground', className)} {...props} />
}

export function TabsTrigger({ value, className, children }: { value: string; className?: string; children: ReactNode }) {
  const tabs = useTabs()
  const active = tabs.value === value
  return (
    <Pressable
      onPress={() => tabs.select(value)}
      aria-selected={active}
      data-state={active ? 'active' : 'inactive'}
      className={cn(
        'flex h-full flex-1 flex-row items-center justify-center gap-1.5 rounded-md border border-transparent px-2 py-1 text-sm font-medium whitespace-nowrap text-foreground transition-[color,background-color,border-color,box-shadow] duration-150 ease-out data-[state=inactive]:active:opacity-60 data-[state=active]:bg-background data-[state=active]:shadow-sm dark:text-muted-foreground dark:data-[state=active]:border-input dark:data-[state=active]:bg-input/30 dark:data-[state=active]:text-foreground',
        className,
      )}
    >
      {typeof children === 'string' ? <Text>{children}</Text> : children}
    </Pressable>
  )
}

export function TabsContent({ value, className, ...props }: ViewProps & { value: string }) {
  const tabs = useTabs()
  if (tabs.value !== value) return null
  return <View data-state="active" className={cn('flex-1', className)} {...props} />
}

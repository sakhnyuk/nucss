// shadcn/ui's Accordion and Collapsible: an item is open or closed (`data-state`); its trigger's chevron turns with
// the state (`[&[data-state=open]>.kit-icon]:rotate-180`, :is() and attributes as written). The content stays
// mounted and its height goes from 0 to `auto` and back as a transition: `interpolate-size: allow-keywords` (CSS
// Values 5) lets `height: auto` interpolate. shadcn animates the same height with keyframes reading
// `--radix-accordion-content-height`, a variable Radix measures in JS; here CSS measures it.
import { Text, View, type ViewProps } from '@nucss/nitro-ui'
import { createContext, useContext, type ReactNode } from 'react'
import { cn } from './cn'
import { Icon } from './icon'
import { Pressable } from './pressable'
import { useControllable } from './state'

const AccordionContext = createContext<{ open: string[]; toggle(item: string): void } | undefined>(undefined)
const ItemContext = createContext<{ value: string; open: boolean } | undefined>(undefined)

function useAccordion() {
  const accordion = useContext(AccordionContext)
  const item = useContext(ItemContext)
  if (accordion === undefined || item === undefined) throw new Error('an Accordion part outside AccordionItem')
  return { accordion, item }
}

/** `type="single"`: one item open at a time (`collapsible` lets it close); `"multiple"`: any. */
export function Accordion({
  type,
  collapsible = true,
  value,
  defaultValue = [],
  onValueChange,
  className,
  children,
}: {
  type: 'single' | 'multiple'
  collapsible?: boolean
  value?: string[]
  defaultValue?: string[]
  onValueChange?: (value: string[]) => void
  className?: string
  children: ReactNode
}) {
  const [open, set] = useControllable(value, defaultValue, onValueChange)
  const toggle = (item: string) => {
    const isOpen = open.includes(item)
    if (type === 'single') set(isOpen ? (collapsible ? [] : open) : [item])
    else set(isOpen ? open.filter((v) => v !== item) : [...open, item])
  }
  return (
    <AccordionContext.Provider value={{ open, toggle }}>
      <View className={className}>{children}</View>
    </AccordionContext.Provider>
  )
}

export function AccordionItem({ value, className, ...props }: ViewProps & { value: string }) {
  const accordion = useContext(AccordionContext)
  const open = accordion?.open.includes(value) ?? false
  return (
    <ItemContext.Provider value={{ value, open }}>
      <View data-state={open ? 'open' : 'closed'} className={cn('border-b border-border last:border-b-0', className)} {...props} />
    </ItemContext.Provider>
  )
}

export function AccordionTrigger({ className, children }: { className?: string; children: ReactNode }) {
  const { accordion, item } = useAccordion()
  return (
    <Pressable
      onPress={() => accordion.toggle(item.value)}
      aria-expanded={item.open}
      data-state={item.open ? 'open' : 'closed'}
      className={cn(
        'flex min-h-11 flex-row items-center justify-between gap-4 py-4 text-left text-sm font-medium text-foreground active:opacity-60 [&[data-state=open]>.kit-icon]:rotate-180',
        className,
      )}
    >
      {typeof children === 'string' ? <Text className="flex-1">{children}</Text> : children}
      <Icon name="chevron-down" className="text-muted-foreground transition-transform duration-200 ease-out" />
    </Pressable>
  )
}

/** The height that opens and closes: 0 or `auto`, a transition between them. */
const growing =
  'overflow-hidden transition-[height] duration-200 ease-out [interpolate-size:allow-keywords] motion-reduce:transition-none data-[state=closed]:h-0 data-[state=open]:h-auto'

export function AccordionContent({ className, ...props }: ViewProps) {
  const { item } = useAccordion()
  return (
    <View data-state={item.open ? 'open' : 'closed'} className={cn(growing, 'text-sm text-foreground')}>
      <View className={cn('pt-0 pb-4', className)} {...props} />
    </View>
  )
}

const CollapsibleContext = createContext<{ open: boolean; setOpen(open: boolean): void } | undefined>(undefined)

export function Collapsible({
  open,
  defaultOpen = false,
  onOpenChange,
  className,
  children,
}: {
  open?: boolean
  defaultOpen?: boolean
  onOpenChange?: (open: boolean) => void
  className?: string
  children: ReactNode
}) {
  const [isOpen, setOpen] = useControllable(open, defaultOpen, onOpenChange)
  return (
    <CollapsibleContext.Provider value={{ open: isOpen, setOpen }}>
      <View data-state={isOpen ? 'open' : 'closed'} className={className}>{children}</View>
    </CollapsibleContext.Provider>
  )
}

function useCollapsible() {
  const c = useContext(CollapsibleContext)
  if (c === undefined) throw new Error('a Collapsible part outside Collapsible')
  return c
}

export function CollapsibleTrigger({ className, children }: { className?: string; children: ReactNode }) {
  const c = useCollapsible()
  return (
    <Pressable onPress={() => c.setOpen(!c.open)} aria-expanded={c.open} data-state={c.open ? 'open' : 'closed'} className={className}>
      {children}
    </Pressable>
  )
}

export function CollapsibleContent({ className, ...props }: ViewProps) {
  const c = useCollapsible()
  return (
    <View data-state={c.open ? 'open' : 'closed'} className={growing}>
      <View className={className} {...props} />
    </View>
  )
}

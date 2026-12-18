// shadcn/ui's Button (https://ui.shadcn.com/docs/components/button), on a native view: the same variants and class
// strings, with `active:` where the web has `hover:` (a touch screen has no hover), and heights that keep a 44 pt
// touch target (Apple's HIG) for the default and large sizes. A press is quick (`active:duration-75`) and the release
// slower (150 ms). A string child becomes a Text, which takes the button's text styles by inheritance, as CSS gives
// them; an icon takes its color.
import { Text } from '@nucss/nitro-ui'
import { cva, type VariantProps } from 'class-variance-authority'
import type { ReactNode } from 'react'
import { cn } from './cn'
import { Pressable, type PressableProps } from './pressable'

export const buttonVariants = cva(
  'flex flex-row shrink-0 items-center justify-center gap-2 rounded-md text-sm font-medium whitespace-nowrap transition-[background-color,color,opacity,scale] duration-150 ease-out active:scale-[0.97] active:duration-75 disabled:pointer-events-none disabled:opacity-50',
  {
    variants: {
      variant: {
        default: 'bg-primary text-primary-foreground shadow-xs active:bg-primary/90',
        destructive: 'bg-destructive text-white shadow-xs active:bg-destructive/90 dark:bg-destructive/60',
        outline: 'border border-border bg-background shadow-xs active:bg-accent active:text-accent-foreground dark:border-input dark:bg-input/30 dark:active:bg-input/50',
        secondary: 'bg-secondary text-secondary-foreground shadow-xs active:bg-secondary/80',
        ghost: 'active:bg-accent active:text-accent-foreground dark:active:bg-accent/50',
        link: 'text-primary underline underline-offset-4 active:opacity-70',
      },
      size: {
        default: 'h-11 px-5',
        sm: 'h-9 gap-1.5 rounded-md px-3',
        lg: 'h-12 rounded-md px-6 text-base',
        icon: 'size-11',
      },
    },
    defaultVariants: { variant: 'default', size: 'default' },
  },
)

export type ButtonProps = Omit<PressableProps, 'children'> & VariantProps<typeof buttonVariants> & { children?: ReactNode }

export function Button({ className, variant, size, children, ...props }: ButtonProps) {
  return (
    <Pressable className={cn(buttonVariants({ variant, size }), className)} {...props}>
      {typeof children === 'string' ? <Text>{children}</Text> : children}
    </Pressable>
  )
}

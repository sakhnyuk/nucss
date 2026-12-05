// The parts of a documentation page: a lead, a support row, sections, examples with their
// code, chip rows, API tables. One column, as a phone has room for.
import { ScrollView, Text, View } from '@nucss/core'
import { useState, type ReactNode } from 'react'
import { cn } from '../kit/cn'
import { Pressable } from '../kit/pressable'
import { schemeClass } from '../theme/ThemeProvider'

/** The page's first paragraph: what the topic is. */
export function Lead({ children }: { children: string }) {
  return <Text className="text-body text-muted-foreground">{children}</Text>
}

/** A paragraph of a page. */
export function P({ children, className }: { children: string; className?: string }) {
  return <Text className={cn('text-subheadline text-foreground', className)}>{children}</Text>
}

export type SupportState = 'yes' | 'partly' | 'no'

/**
 * Where it works, as NativeWind's compatibility tables say it: per platform, and what waits on which piece of work.
 * Stated from what was run (the parity reports, the app's own tests), never from reading.
 */
export function Support({ ios, android, note }: { ios: SupportState; android: SupportState; note?: string }) {
  return (
    <View className="flex flex-col gap-2 rounded-lg border border-border p-3">
      <View className="flex flex-row gap-2">
        <SupportChip platform="iOS" state={ios} />
        <SupportChip platform="Android" state={android} />
      </View>
      {note === undefined ? null : <Text className="text-footnote text-muted-foreground">{note}</Text>}
    </View>
  )
}

const supportText: Record<SupportState, string> = { yes: 'works', partly: 'partly', no: 'not yet' }

function SupportChip({ platform, state }: { platform: string; state: SupportState }) {
  return (
    <View
      className={cn(
        'rounded-full px-2.5 py-1',
        state === 'yes' && 'bg-green-500/15',
        state === 'partly' && 'bg-amber-500/15',
        state === 'no' && 'bg-red-500/15',
      )}
    >
      <Text
        className={cn(
          'text-caption font-medium',
          state === 'yes' && 'text-green-800 dark:text-green-400',
          state === 'partly' && 'text-amber-800 dark:text-amber-400',
          state === 'no' && 'text-red-800 dark:text-red-400',
        )}
      >
        {`${platform}: ${supportText[state]}`}
      </Text>
    </View>
  )
}

/** A titled part of a page. */
export function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <View className="flex flex-col gap-3">
      <Text className="text-title3 font-semibold text-foreground">{title}</Text>
      <View className="flex flex-col gap-8">{children}</View>
    </View>
  )
}

/** Code as written, in a monospaced font; long lines scroll sideways. */
export function Code({ children }: { children: string }) {
  return (
    <ScrollView className="rounded-lg bg-muted">
      <View className="flex flex-row p-3">
        <Text className="shrink-0 font-mono text-footnote text-foreground">{children}</Text>
      </View>
    </ScrollView>
  )
}

/** A row of choices, one of them current: a variant, a size, a value of the example. */
export function Chips<const T extends string>({ label, options, value, onChange }: { label?: string; options: readonly T[]; value: NoInfer<T>; onChange: (next: NoInfer<T>) => void }) {
  return (
    <View className="flex flex-col gap-1.5">
      {label === undefined ? null : <Text className="text-caption font-medium text-muted-foreground">{label}</Text>}
      <View className="flex flex-row flex-wrap gap-2">
        {options.map((option) => (
          <Pressable
            key={option}
            onPress={() => onChange(option)}
            className={cn(
              'flex min-h-11 items-center justify-center rounded-md border px-3',
              option === value ? 'border-primary bg-primary' : 'border-border bg-background',
            )}
          >
            <Text className={cn('text-subheadline font-medium', option === value ? 'text-primary-foreground' : 'text-foreground')}>{option}</Text>
          </Pressable>
        ))}
      </View>
    </View>
  )
}

type Scheme = 'app' | 'light' | 'dark'

/**
 * One example: a live preview and the code that draws it. The preview can be put in the other color scheme
 * (`.light` / `.dark` and the app's theme classes on its view), as a docs page shows a light and a dark card.
 */
export function Example({
  title,
  description,
  code,
  controls,
  children,
  previewClassName,
  initialScheme = 'app',
}: {
  title?: string
  description?: string
  code: string
  controls?: ReactNode
  children: ReactNode
  previewClassName?: string
  /** The preview's scheme at first (the app's, or forced). */
  initialScheme?: Scheme
}) {
  const [scheme, setScheme] = useState<Scheme>(initialScheme)
  return (
    <View className="flex flex-col gap-3">
      {title === undefined ? null : <Text className="text-headline text-foreground">{title}</Text>}
      {description === undefined ? null : <Text className="text-subheadline text-muted-foreground">{description}</Text>}
      <View className="overflow-hidden rounded-xl border border-border">
        {/* A preview in another scheme is `color-scheme: light | dark` (the tokens are light-dark()) and restates the
            text color: `color` is inherited as a computed value, so text under it would keep the app's (a ghost
            button's label, a Label). */}
        <View className={cn('bg-background p-4 text-foreground', schemeClass(scheme === 'app' ? undefined : scheme))}>
          <View className={cn('flex flex-col', previewClassName)}>{children}</View>
        </View>
        <View className="flex flex-col gap-3 border-t border-border bg-card p-3">
          {controls}
          <Chips label="Scheme" options={['app', 'light', 'dark'] as const} value={scheme} onChange={setScheme} />
        </View>
      </View>
      <Code>{code}</Code>
    </View>
  )
}

/** A component's props or a utility's CSS: name, what it takes, what it does. */
export function ApiTable({ rows, headers = ['Prop', 'Type', 'Default'] }: { rows: string[][]; headers?: string[] }) {
  return (
    <View className="overflow-hidden rounded-lg border border-border">
      <View className="flex flex-row bg-muted/50">
        {headers.map((h) => (
          <Text key={h} className="flex-1 px-3 py-2 text-footnote font-semibold text-foreground">{h}</Text>
        ))}
      </View>
      {rows.map((row) => (
        <View key={row.join('|')} className="flex flex-row border-t border-border">
          {row.map((cell, i) => (
            <Text key={i} className={cn('flex-1 px-3 py-2 text-footnote text-foreground', i === 0 && 'font-mono font-medium')}>{cell}</Text>
          ))}
        </View>
      ))}
    </View>
  )
}

/** A gap the page shows instead of hiding: what doesn't work yet and what it waits on. */
export function Gap({ children }: { children: string }) {
  return (
    <View className="flex flex-row gap-2 rounded-lg border border-amber-500/40 bg-amber-500/10 p-3">
      <Text className="self-start text-caption font-semibold text-amber-800 dark:text-amber-400">Not yet</Text>
      <Text className="flex-1 text-caption text-amber-900 dark:text-amber-200">{children}</Text>
    </View>
  )
}

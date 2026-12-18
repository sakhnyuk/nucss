// What the mail screens share: the screen with its bottom toolbar, avatars, label chips and a conversation's row.
import { useSafeAreaInsets } from 'nitro-ui-renderer'
import { SharedElement } from 'nitro-ui-navigation'
import { ScrollView, Text, View } from '@nucss/nitro-ui'
import type { ReactNode } from 'react'
import { cn } from '../../kit/cn'
import { Pressable } from '../../kit/pressable'
import { BlockIcon, type BlockIconName } from '../icons'
import { initials, listTime } from './format'
import { ME, type Person, type ThreadSummary } from './store'

/**
 * A mail screen: its content scrolls under the native navigation bar and ends clear of the theme button or the
 * toolbar; a toolbar, when it has one, stays above the tab bar (the screen's safe area holds both bars).
 */
export function MailScreen({ children, toolbar }: { children: ReactNode; toolbar?: ReactNode }) {
  const insets = useSafeAreaInsets()
  return (
    <View className="relative flex min-h-0 flex-1 flex-col bg-background" layout={{ paddingTop: insets.top }}>
      <ScrollView className="min-h-0 flex-1">
        <View className="flex flex-col" layout={{ paddingBottom: insets.bottom + 80 }}>
          {children}
        </View>
      </ScrollView>
      {toolbar === undefined ? null : (
        <View
          className="absolute inset-x-0 flex h-14 flex-row items-center gap-2 border-t border-border bg-background px-2"
          layout={{ bottom: insets.bottom }}
        >
          {toolbar}
        </View>
      )}
    </View>
  )
}

/** A toolbar button: an icon in a 44 pt circle. */
export function ToolbarButton({ icon, label, onPress, active }: { icon: BlockIconName; label: string; onPress: () => void; active?: boolean }) {
  return (
    <Pressable
      aria-label={label}
      onPress={onPress}
      className="flex size-11 items-center justify-center rounded-full text-blue-500 transition-[background-color,scale] duration-150 active:scale-90 active:bg-accent"
    >
      <BlockIcon name={icon} className={cn('size-[22px]', active === true && 'text-amber-500')} />
    </Pressable>
  )
}

// Avatar tints, picked by the address: a gradient from a light to a deeper shade.
const TINTS = [
  'from-rose-400 to-rose-600',
  'from-amber-400 to-orange-600',
  'from-emerald-400 to-emerald-700',
  'from-sky-400 to-blue-600',
  'from-violet-400 to-violet-700',
  'from-fuchsia-400 to-pink-600',
  'from-teal-400 to-cyan-700',
  'from-indigo-400 to-indigo-700',
]

function tint(person: Person): string {
  if (person.email === ME.email) return 'from-zinc-400 to-zinc-600'
  let h = 0
  for (const c of person.email) h = (h * 31 + c.charCodeAt(0)) >>> 0
  return TINTS[h % TINTS.length]!
}

export function MailAvatar({ person, size = 'md' }: { person: Person; size?: 'sm' | 'md' | 'lg' }) {
  return (
    <View
      className={cn(
        'flex shrink-0 items-center justify-center rounded-full bg-linear-to-br',
        tint(person),
        size === 'sm' ? 'size-8' : size === 'md' ? 'size-10' : 'size-12',
      )}
    >
      <Text className={cn('font-semibold text-white', size === 'lg' ? 'text-headline' : size === 'md' ? 'text-subheadline' : 'text-caption')}>
        {initials(person.name)}
      </Text>
    </View>
  )
}

const LABEL_COLORS: Record<string, string> = {
  work: 'bg-blue-500',
  personal: 'bg-emerald-500',
  travel: 'bg-amber-500',
  finance: 'bg-violet-500',
}

/** A label's color dot. */
export function LabelDot({ label, className }: { label: string; className?: string }) {
  return <View className={cn('size-2 rounded-full', LABEL_COLORS[label] ?? 'bg-muted-foreground', className)} />
}

/** A label as a chip: its dot and its name. */
export function LabelChip({ label }: { label: string }) {
  return (
    <View className="flex flex-row items-center gap-1.5 rounded-full bg-secondary px-2 py-0.5">
      <LabelDot label={label} className="size-1.5" />
      <Text className="text-caption text-secondary-foreground">{label}</Text>
    </View>
  )
}

/** Who a row names: the sender, or the recipients in Sent and Drafts. */
function who(summary: ThreadSummary, mailbox: string): string {
  const m = summary.latest
  if (mailbox === 'sent' || mailbox === 'drafts' || m.from.email === ME.email) {
    const to = m.to.map((p) => p.name).join(', ')
    return to === '' ? 'No recipients' : `To: ${to}`
  }
  return m.from.name
}

/** A conversation in a mailbox: the avatar (one end of the shared element to the message), who, when, subject, preview. */
export function ThreadRow({ summary, mailbox, now, onPress }: { summary: ThreadSummary; mailbox: string; now: number; onPress: () => void }) {
  const m = summary.latest
  const unread = summary.unread
  const draft = m.folder === 'drafts'
  return (
    <Pressable onPress={onPress} className="flex flex-row items-start gap-3 pl-2 pr-4 active:bg-accent" data-state={unread ? 'unread' : 'read'}>
      <View className="flex w-2.5 items-center pt-[30px]">
        {unread ? <View className="size-2.5 rounded-full bg-blue-500" /> : null}
      </View>
      <View className="pt-3">
        <SharedElement id={`avatar-${summary.threadId}`}>
          <MailAvatar person={mailbox === 'sent' || draft ? (m.to[0] ?? ME) : m.from} />
        </SharedElement>
      </View>
      <View className="flex min-w-0 flex-1 flex-col gap-0.5 border-b border-border py-3">
        <View className="flex flex-row items-center gap-2">
          <Text className={cn('min-w-0 flex-1 truncate text-body text-foreground', unread && 'font-semibold')}>
            {who(summary, mailbox)}
            {summary.count > 1 ? <Text className="font-normal text-muted-foreground">{`  ${summary.count}`}</Text> : null}
          </Text>
          {summary.starred ? <BlockIcon name="star" className="size-3.5 text-amber-500" /> : null}
          <Text className={cn('text-footnote', unread ? 'text-blue-500' : 'text-muted-foreground')}>{listTime(m.date, now)}</Text>
        </View>
        <View className="flex flex-row items-center gap-1.5">
          {draft ? <Text className="text-subheadline font-medium text-destructive">Draft</Text> : null}
          <Text className={cn('min-w-0 flex-1 truncate text-subheadline text-foreground', unread && 'font-semibold')}>{m.subject === '' ? '(No subject)' : m.subject}</Text>
        </View>
        <Text className="line-clamp-2 text-subheadline text-muted-foreground">{m.body}</Text>
        {summary.labels.length > 0 || summary.attachments > 0 ? (
          <View className="flex flex-row flex-wrap items-center gap-1.5 pt-1.5">
            {summary.attachments > 0 ? (
              <View className="flex flex-row items-center gap-1 rounded-full border border-border px-2 py-0.5">
                <BlockIcon name="paperclip" className="size-3 text-muted-foreground" />
                <Text className="text-caption text-muted-foreground">{String(summary.attachments)}</Text>
              </View>
            ) : null}
            {summary.labels.map((label) => (
              <LabelChip key={label} label={label} />
            ))}
          </View>
        ) : null}
      </View>
    </Pressable>
  )
}

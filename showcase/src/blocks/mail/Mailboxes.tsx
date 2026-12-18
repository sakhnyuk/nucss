// The Mail app's first screen: the mailboxes with their counts, the labels, and the app's source.
import { useNavigation } from 'nitro-ui-navigation'
import { Text, View } from '@nucss/nitro-ui'
import type { ReactNode } from 'react'
import { Icon } from '../../kit/icon'
import { cn } from '../../kit/cn'
import { Pressable } from '../../kit/pressable'
import { appRoute, SourceRow } from '../app'
import { BlockIcon, type BlockIconName } from '../icons'
import { useMail } from './MailStore'
import { LabelDot, MailScreen } from './parts'
import { counts, LABELS, MAILBOXES, mailboxTitle, type MailboxId } from './store'

const ICONS: Record<string, BlockIconName> = { inbox: 'inbox', starred: 'star', sent: 'send', drafts: 'file-text', archive: 'archive', trash: 'trash-2' }

function Row({ first, icon, title, count, onPress }: { first: boolean; icon: ReactNode; title: string; count: number; onPress: () => void }) {
  return (
    <Pressable onPress={onPress} className="flex min-h-12 flex-row items-center gap-3 pl-4 active:bg-accent">
      <View className="flex w-6 items-center">{icon}</View>
      <View className={cn('flex min-h-12 flex-1 flex-row items-center gap-2 pr-4', !first && 'border-t border-border')}>
        <Text className="flex-1 text-body text-card-foreground">{title}</Text>
        {count > 0 ? <Text className="text-body text-muted-foreground">{String(count)}</Text> : null}
        <Icon name="chevron-right" className="text-muted-foreground/70" />
      </View>
    </Pressable>
  )
}

function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <View className="flex flex-col gap-2">
      <Text className="px-4 text-footnote font-medium text-muted-foreground uppercase">{title}</Text>
      <View className="overflow-hidden rounded-xl border border-border bg-card">{children}</View>
    </View>
  )
}

export function Mailboxes() {
  const navigation = useNavigation<{ push(name: string, params: object): void }>()
  const mail = useMail()
  const count = counts(mail)
  const open = (mailbox: MailboxId) => navigation.push(appRoute('mail', 'mailbox'), { mailbox })
  return (
    <MailScreen>
      <View className="flex flex-col gap-6 px-4 pt-4">
        <Group title="Mailboxes">
          {MAILBOXES.map((m, i) => (
            <Row
              key={m.id}
              first={i === 0}
              icon={<BlockIcon name={ICONS[m.id]!} className={cn('size-[22px]', m.id === 'starred' ? 'text-amber-500' : 'text-blue-500')} />}
              title={m.title}
              count={count[m.id] ?? 0}
              onPress={() => open(m.id)}
            />
          ))}
        </Group>
        <Group title="Labels">
          {LABELS.map((label, i) => (
            <Row
              key={label}
              first={i === 0}
              icon={<LabelDot label={label} className="size-3" />}
              title={mailboxTitle(`label:${label}`)}
              count={count[`label:${label}`] ?? 0}
              onPress={() => open(`label:${label}`)}
            />
          ))}
        </Group>
        <Text className="text-center text-footnote text-muted-foreground">Updated just now</Text>
        <SourceRow app="mail" />
      </View>
    </MailScreen>
  )
}

// A conversation: its subject and labels, the earlier messages collapsed to a line each (a tap opens one), the latest
// open, and a toolbar to archive, delete, star or reply. Opening it marks it read.
import { useNavigation, useRoute, SharedElement } from 'nitro-ui-navigation'
import { Text, View } from '@nucss/nitro-ui'
import { useEffect, useState } from 'react'
import { Pressable } from '../../kit/pressable'
import { appRoute } from '../app'
import { BlockIcon } from '../icons'
import { messageTime, listTime } from './format'
import { useMail, useMailDispatch } from './MailStore'
import { LabelChip, MailAvatar, MailScreen, ToolbarButton } from './parts'
import { thread, type Message as MailMessage, type MailState } from './store'

interface MessageParams {
  threadId?: string
  mailbox?: string
}

/** The conversation a route opens: the first in the Inbox when none is given (a screen opened by itself). */
export function routeThread(mail: MailState, params: object | undefined): string {
  const given = (params as MessageParams | undefined)?.threadId
  return given ?? mail.messages.find((m) => m.folder === 'inbox')?.threadId ?? 't1'
}

function Collapsed({ message, now, onPress }: { message: MailMessage; now: number; onPress: () => void }) {
  return (
    <Pressable onPress={onPress} className="flex flex-row items-center gap-3 border-b border-border px-4 py-3 active:bg-accent">
      <MailAvatar person={message.from} size="sm" />
      <View className="flex min-w-0 flex-1 flex-col">
        <View className="flex flex-row items-center gap-2">
          <Text className="min-w-0 flex-1 truncate text-subheadline font-medium text-foreground">{message.from.name}</Text>
          <Text className="text-footnote text-muted-foreground">{listTime(message.date, now)}</Text>
        </View>
        <Text className="truncate text-subheadline text-muted-foreground">{message.body}</Text>
      </View>
    </Pressable>
  )
}

function Expanded({ message, now, shared, onPress }: { message: MailMessage; now: number; shared?: string; onPress?: () => void }) {
  const avatar = <MailAvatar person={message.from} size="lg" />
  const header = (
    <View className="flex flex-row items-center gap-3">
      {shared === undefined ? avatar : <SharedElement id={shared}>{avatar}</SharedElement>}
      <View className="flex min-w-0 flex-1 flex-col">
        <View className="flex flex-row items-center gap-2">
          <Text className="min-w-0 flex-1 truncate text-headline text-foreground">{message.from.name}</Text>
          <Text className="text-footnote text-muted-foreground">{messageTime(message.date, now)}</Text>
        </View>
        <Text className="truncate text-footnote text-muted-foreground">{`To: ${message.to.map((p) => p.name).join(', ')}`}</Text>
      </View>
    </View>
  )
  return (
    <View className="flex flex-col gap-4 border-b border-border px-4 py-4">
      {onPress === undefined ? header : <Pressable onPress={onPress}>{header}</Pressable>}
      <Text className="text-body leading-relaxed text-foreground">{message.body}</Text>
      {message.attachments.length > 0 ? (
        <View className="flex flex-col gap-2">
          {message.attachments.map((a) => (
            <View key={a.name} className="flex flex-row items-center gap-3 rounded-xl border border-border bg-card p-3">
              <View className="flex size-10 items-center justify-center rounded-lg bg-secondary">
                <BlockIcon name="paperclip" className="size-5 text-muted-foreground" />
              </View>
              <View className="flex min-w-0 flex-1 flex-col">
                <Text className="truncate text-subheadline font-medium text-card-foreground">{a.name}</Text>
                <Text className="text-caption text-muted-foreground">{a.size}</Text>
              </View>
            </View>
          ))}
        </View>
      ) : null}
    </View>
  )
}

export function Message() {
  const navigation = useNavigation<{ push(name: string, params?: object): void; goBack(): void }>()
  const params = useRoute().params
  const mail = useMail()
  const dispatch = useMailDispatch()
  const threadId = routeThread(mail, params)
  const fromTrash = (params as MessageParams | undefined)?.mailbox === 'trash'
  const messages = thread(mail, threadId, fromTrash)
  const latest = messages[messages.length - 1]
  const [open, setOpen] = useState<ReadonlySet<string>>(new Set())
  const now = Date.now()

  useEffect(() => {
    dispatch({ type: 'open', threadId })
  }, [dispatch, threadId])

  if (latest === undefined) {
    return (
      <MailScreen>
        <Text className="px-4 pt-24 text-center text-subheadline text-muted-foreground">This conversation is no longer here.</Text>
      </MailScreen>
    )
  }
  const toggle = (id: string) => setOpen((s) => (s.has(id) ? new Set([...s].filter((x) => x !== id)) : new Set([...s, id])))
  const starred = messages.some((m) => m.starred)
  const labels = [...new Set(messages.flatMap((m) => m.labels))]
  const subject = messages[0]!.subject
  return (
    <MailScreen
      toolbar={
        <>
          <ToolbarButton icon="archive" label="Archive" onPress={() => { dispatch({ type: 'archive', threadId }); navigation.goBack() }} />
          <ToolbarButton icon="trash-2" label="Delete" onPress={() => { dispatch({ type: 'delete', threadId }); navigation.goBack() }} />
          <ToolbarButton icon="star" label={starred ? 'Remove star' : 'Star'} active={starred} onPress={() => dispatch({ type: 'star', threadId })} />
          <View className="flex-1" />
          <ToolbarButton icon="reply" label="Reply" onPress={() => navigation.push(appRoute('mail', 'compose'), { replyTo: threadId })} />
        </>
      }
    >
      <View className="flex flex-col gap-2 border-b border-border px-4 pt-3 pb-4">
        <Text className="text-title2 font-bold text-foreground">{subject}</Text>
        {labels.length > 0 || messages.length > 1 ? (
          <View className="flex flex-row flex-wrap items-center gap-1.5">
            {labels.map((label) => (
              <LabelChip key={label} label={label} />
            ))}
            {messages.length > 1 ? <Text className="text-caption text-muted-foreground">{`${messages.length} messages`}</Text> : null}
          </View>
        ) : null}
      </View>
      {messages.map((m) =>
        m === latest ? (
          <Expanded key={m.id} message={m} now={now} shared={`avatar-${threadId}`} />
        ) : open.has(m.id) ? (
          <Expanded key={m.id} message={m} now={now} onPress={() => toggle(m.id)} />
        ) : (
          <Collapsed key={m.id} message={m} now={now} onPress={() => toggle(m.id)} />
        ),
      )}
    </MailScreen>
  )
}

// A list and its detail: an inbox whose rows open a message. Rows are clamped to one line (`line-clamp-1`), unread
// ones carry a dot; the message view replaces the list, with a way back. It is the first screen of the Mail app.
import { Text, View } from '@nucss/core'
import { useState } from 'react'
import { Avatar } from '../kit/avatar'
import { Badge } from '../kit/badge'
import { Button } from '../kit/button'
import { cn } from '../kit/cn'
import { Pressable } from '../kit/pressable'
import { Separator } from '../kit/separator'
import { Screen } from '../shell/Screen'
import { SourceRow } from './app'

const senders = ['William Smith', 'Alice Smith', 'Bob Johnson', 'Emily Davis', 'Michael Wilson', 'Sarah Brown', 'David Lee', 'Olivia Wilson', 'James Martin', 'Sophia White']
const subjects = ['Meeting tomorrow', 'Re: Project update', 'Weekend plans', 'Re: Question about budget', 'Important announcement', 'Re: Feedback on proposal', 'New project idea', 'Vacation plans', 'Re: Conference registration', 'Team dinner']
const labels = [['meeting', 'work'], ['work'], ['personal'], ['work', 'budget'], ['meeting', 'important'], ['work'], ['ideas'], ['personal'], ['work'], ['personal']]

const messages = senders.map((from, i) => ({
  id: i,
  from,
  email: `${from.split(' ')[0]!.toLowerCase()}@example.com`,
  subject: subjects[i]!,
  labels: labels[i]!,
  time: i === 0 ? '09:34' : i < 3 ? 'Yesterday' : `${i} days ago`,
  unread: i % 3 === 0,
  body: `Hi, let's have a look at ${subjects[i]!.replace('Re: ', '').toLowerCase()}. I've put together a few notes and I'd like to hear what you think before we decide. Please come prepared with your ideas and any questions. Looking forward to it.`,
}))

type Message = (typeof messages)[number]

function Row({ message, onPress }: { message: Message; onPress: () => void }) {
  return (
    <Pressable onPress={onPress} className="flex flex-col gap-2 rounded-lg border border-border p-3 active:bg-accent">
      <View className="flex flex-row items-center gap-2">
        <Text className="flex-1 font-semibold text-foreground">{message.from}</Text>
        {message.unread ? <View className="size-2 rounded-full bg-blue-600" /> : null}
        <Text className={cn('text-xs', message.unread ? 'text-foreground' : 'text-muted-foreground')}>{message.time}</Text>
      </View>
      <Text className="text-xs font-medium text-foreground">{message.subject}</Text>
      <Text className="line-clamp-2 text-xs text-muted-foreground">{message.body}</Text>
      <View className="flex flex-row gap-2">
        {message.labels.map((label) => (
          <Badge key={label} variant={label === 'work' ? 'default' : 'secondary'}>{label}</Badge>
        ))}
      </View>
    </Pressable>
  )
}

function Detail({ message, onBack }: { message: Message; onBack: () => void }) {
  return (
    <View className="flex flex-col gap-4">
      <Button variant="ghost" size="sm" className="self-start" onPress={onBack}>Back to inbox</Button>
      <View className="flex flex-row items-start gap-3">
        <Avatar fallback={message.from.split(' ').map((w) => w[0]).join('')} />
        <View className="flex flex-1 flex-col gap-0.5">
          <Text className="font-semibold text-foreground">{message.from}</Text>
          <Text className="text-xs text-foreground">{message.subject}</Text>
          <Text className="text-xs text-muted-foreground">{`Reply-To: ${message.email}`}</Text>
        </View>
        <Text className="text-xs text-muted-foreground">{message.time}</Text>
      </View>
      <Separator />
      <Text className="text-sm leading-6 text-foreground">{message.body}</Text>
      <Separator />
      <View className="flex flex-row justify-end gap-2">
        <Button variant="outline" size="sm">Forward</Button>
        <Button size="sm">Reply</Button>
      </View>
    </View>
  )
}

export function Inbox() {
  const [open, setOpen] = useState<Message | undefined>(undefined)
  if (open !== undefined) return <Detail message={open} onBack={() => setOpen(undefined)} />
  return (
    <View className="flex flex-col gap-2">
      {messages.map((m) => (
        <Row key={m.id} message={m} onPress={() => setOpen(m)} />
      ))}
    </View>
  )
}

/** The Mail app's first screen: the inbox, then the app's source. */
export function InboxApp() {
  return (
    <Screen>
      <Inbox />
      <SourceRow app="mail" />
    </Screen>
  )
}

// A mailbox: a search field, its conversations latest first, and a toolbar with the mailbox's state and Compose.
import { useNavigation, useRoute } from 'nitro-ui-navigation'
import { Text, View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Icon } from '../../kit/icon'
import { Input } from '../../kit/input'
import { appRoute } from '../app'
import { BlockIcon } from '../icons'
import { useMail } from './MailStore'
import { MailScreen, ThreadRow, ToolbarButton } from './parts'
import { counts, mailboxTitle, threadsIn, type MailboxId } from './store'

/** The mailbox a route opens: Inbox when none is given (a screen opened by itself). */
export function routeMailbox(params: object | undefined): MailboxId {
  return (params as { mailbox?: MailboxId } | undefined)?.mailbox ?? 'inbox'
}

export function Mailbox() {
  const navigation = useNavigation<{ push(name: string, params?: object): void }>()
  const mailbox = routeMailbox(useRoute().params)
  const mail = useMail()
  const [query, setQuery] = useState('')
  const threads = threadsIn(mail, mailbox, query)
  const unread = counts(mail)[mailbox] ?? 0
  const now = Date.now()
  return (
    <MailScreen
      toolbar={
        <>
          <View className="size-11" />
          <View className="flex flex-1 flex-col items-center">
            <Text className="text-caption font-medium text-foreground">Updated just now</Text>
            <Text className="text-caption2 text-muted-foreground">
              {mailbox === 'drafts' ? `${threads.length} drafts` : unread > 0 && mailbox !== 'starred' ? `${unread} unread` : `${threads.length} conversations`}
            </Text>
          </View>
          <ToolbarButton icon="square-pen" label="New message" onPress={() => navigation.push(appRoute('mail', 'compose'))} />
        </>
      }
    >
      <View className="relative mx-4 mt-2 mb-1">
        <Input placeholder={`Search ${mailboxTitle(mailbox)}`} onTextChanged={(change) => setQuery(change.text)} className="h-10 rounded-lg border-transparent bg-secondary pl-9 shadow-none dark:bg-secondary" />
        <View className="pointer-events-none absolute top-0 bottom-0 left-3 flex items-center">
          <Icon name="search" className="text-muted-foreground" />
        </View>
      </View>
      {threads.length === 0 ? (
        <View className="flex flex-col items-center gap-2 px-8 pt-24">
          <BlockIcon name={query.trim() === '' ? 'inbox' : 'tag'} className="size-10 text-muted-foreground/60" />
          <Text className="text-headline text-foreground">{query.trim() === '' ? 'No mail' : 'No results'}</Text>
          <Text className="text-center text-subheadline text-muted-foreground">
            {query.trim() === '' ? `${mailboxTitle(mailbox)} is empty.` : `Nothing in ${mailboxTitle(mailbox)} matches "${query.trim()}".`}
          </Text>
        </View>
      ) : (
        threads.map((summary) => (
          <ThreadRow
            key={summary.threadId}
            summary={summary}
            mailbox={mailbox}
            now={now}
            onPress={() =>
              mailbox === 'drafts'
                ? navigation.push(appRoute('mail', 'compose'), { draftId: summary.latest.id })
                : navigation.push(appRoute('mail', 'message'), { threadId: summary.threadId, mailbox })
            }
          />
        ))
      )}
    </MailScreen>
  )
}

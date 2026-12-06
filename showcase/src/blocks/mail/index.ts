// The Mail app (src/blocks/app.tsx): Mailboxes first, then a mailbox, a conversation, Compose in a sheet, and the
// files it is made of.
import type { BlockApp } from '../app'
import { Compose } from './Compose'
import composeSource from './Compose.tsx?source'
import { Mailbox, routeMailbox } from './Mailbox'
import mailboxSource from './Mailbox.tsx?source'
import { Mailboxes } from './Mailboxes'
import mailboxesSource from './Mailboxes.tsx?source'
import { Message } from './Message'
import messageSource from './Message.tsx?source'
import mailStoreSource from './MailStore.tsx?source'
import partsSource from './parts.tsx?source'
import { mailboxTitle } from './store'
import storeSource from './store.ts?source'
import dataSource from './data.ts?source'
import formatSource from './format.ts?source'
import indexSource from './index.ts?source'

export const mail: BlockApp = {
  name: 'mail',
  title: 'Mail',
  summary: 'Mailboxes, conversations, search',
  Root: Mailboxes,
  screens: [
    { name: 'mailbox', title: 'Inbox', Screen: Mailbox, options: ({ route }) => ({ title: mailboxTitle(routeMailbox(route.params)) }) },
    {
      name: 'message',
      title: '',
      Screen: Message,
      // The row's avatar and the message's are one shared element: the transition grows one into the other.
      options: ({ route }) => {
        const threadId = (route.params as { threadId?: string } | undefined)?.threadId
        return { title: mailboxTitle(routeMailbox(route.params)), sharedElementId: threadId === undefined ? undefined : `avatar-${threadId}` }
      },
    },
    {
      name: 'compose',
      title: 'New Message',
      Screen: Compose,
      // A sheet at 60% or the full height, opened full; its own row holds Cancel and Send.
      options: { presentation: 'modal', sheetAllowedDetents: [0.6, 1], sheetInitialDetentIndex: 'last', sheetGrabberVisible: true, headerShown: false },
    },
  ],
  files: [
    { path: 'Mailboxes.tsx', code: mailboxesSource },
    { path: 'Mailbox.tsx', code: mailboxSource },
    { path: 'Message.tsx', code: messageSource },
    { path: 'Compose.tsx', code: composeSource },
    { path: 'parts.tsx', code: partsSource },
    { path: 'MailStore.tsx', code: mailStoreSource },
    { path: 'store.ts', code: storeSource },
    { path: 'data.ts', code: dataSource },
    { path: 'format.ts', code: formatSource },
    { path: 'index.ts', code: indexSource },
  ],
}

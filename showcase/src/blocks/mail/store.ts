// The mail app's state, in plain TypeScript: the messages, what each action does to them, and what the screens read
// (the mailboxes' counts, a mailbox's threads, a thread's messages). MailStore.tsx gives it to React.

export type Folder = 'inbox' | 'sent' | 'drafts' | 'archive' | 'trash'
/** A folder, the starred messages, or a label (`label:work`). */
export type MailboxId = Folder | 'starred' | `label:${string}`

export interface Person {
  name: string
  email: string
}

export interface Attachment {
  name: string
  size: string
}

export interface Message {
  id: string
  threadId: string
  folder: Folder
  from: Person
  to: Person[]
  subject: string
  body: string
  /** Milliseconds since the epoch. */
  date: number
  read: boolean
  starred: boolean
  labels: string[]
  attachments: Attachment[]
}

/** What Compose holds: addresses as typed, comma-separated. */
export interface Draft {
  /** The draft's message, once it was saved. */
  id?: string
  to: string
  subject: string
  body: string
  /** The thread a reply goes to. */
  replyTo?: string
}

export interface MailState {
  messages: Message[]
  /** The next number for a new message's or thread's id. */
  next: number
}

export type Action =
  | { type: 'open'; threadId: string }
  | { type: 'star'; threadId: string }
  | { type: 'archive'; threadId: string }
  | { type: 'delete'; threadId: string }
  | { type: 'send'; draft: Draft; now: number }
  | { type: 'saveDraft'; draft: Draft; now: number }
  | { type: 'discardDraft'; id: string }

export const ME: Person = { name: 'You', email: 'you@example.com' }

export const MAILBOXES: { id: Folder | 'starred'; title: string }[] = [
  { id: 'inbox', title: 'Inbox' },
  { id: 'starred', title: 'Starred' },
  { id: 'sent', title: 'Sent' },
  { id: 'drafts', title: 'Drafts' },
  { id: 'archive', title: 'Archive' },
  { id: 'trash', title: 'Trash' },
]

export const LABELS = ['work', 'personal', 'travel', 'finance'] as const

export function mailboxTitle(id: MailboxId): string {
  if (id.startsWith('label:')) {
    const label = id.slice('label:'.length)
    return label.charAt(0).toUpperCase() + label.slice(1)
  }
  return MAILBOXES.find((m) => m.id === id)?.title ?? id
}

/** The addresses typed, each with the name the mail already has for it (a known sender or recipient). */
function recipients(state: MailState, text: string): Person[] {
  const known = new Map<string, Person>()
  for (const m of state.messages) for (const p of [m.from, ...m.to]) known.set(p.email.toLowerCase(), p)
  return parseAddresses(text).map((p) => known.get(p.email.toLowerCase()) ?? p)
}

export function reduce(state: MailState, action: Action): MailState {
  const inThread = (id: string) => (m: Message) => m.threadId === id && m.folder !== 'drafts'
  const update = (test: (m: Message) => boolean, change: (m: Message) => Partial<Message>) => ({
    ...state,
    messages: state.messages.map((m) => (test(m) ? { ...m, ...change(m) } : m)),
  })
  switch (action.type) {
    case 'open':
      return update(inThread(action.threadId), () => ({ read: true }))
    case 'star': {
      // A thread is starred while one of its messages is: the star takes them all off, or goes on the latest.
      const messages = state.messages.filter(inThread(action.threadId))
      if (messages.some((m) => m.starred)) return update(inThread(action.threadId), () => ({ starred: false }))
      const latest = messages.reduce<Message | undefined>((a, m) => (a === undefined || m.date > a.date ? m : a), undefined)
      return latest === undefined ? state : update((m) => m.id === latest.id, () => ({ starred: true }))
    }
    case 'archive':
      return update((m) => inThread(action.threadId)(m) && m.folder === 'inbox', () => ({ folder: 'archive' }))
    case 'delete': {
      const thread = inThread(action.threadId)
      // In the Trash, deleting removes the thread's messages there; elsewhere they move to the Trash.
      if (state.messages.some((m) => thread(m) && m.folder !== 'trash')) return update(thread, () => ({ folder: 'trash' }))
      return { ...state, messages: state.messages.filter((m) => !thread(m)) }
    }
    case 'send': {
      const { draft, now } = action
      const to = recipients(state, draft.to)
      if (to.length === 0) return state
      const original = draft.replyTo === undefined ? undefined : state.messages.find((m) => m.threadId === draft.replyTo)
      const message: Message = {
        id: `m${state.next}`,
        threadId: draft.replyTo ?? `t${state.next}`,
        folder: 'sent',
        from: ME,
        to,
        subject: draft.subject.trim() === '' ? '(No subject)' : draft.subject.trim(),
        body: draft.body,
        date: now,
        read: true,
        starred: false,
        labels: original?.labels ?? [],
        attachments: [],
      }
      const messages = state.messages.filter((m) => m.id !== draft.id)
      return { messages: [...messages, message], next: state.next + 1 }
    }
    case 'saveDraft': {
      const { draft, now } = action
      const empty = draft.to.trim() === '' && draft.subject.trim() === '' && draft.body.trim() === ''
      const others = state.messages.filter((m) => m.id !== draft.id)
      if (empty) return draft.id === undefined ? state : { ...state, messages: others }
      const id = draft.id ?? `m${state.next}`
      const message: Message = {
        id,
        threadId: draft.replyTo ?? `t${state.next}`,
        folder: 'drafts',
        from: ME,
        to: recipients(state, draft.to),
        subject: draft.subject.trim(),
        body: draft.body,
        date: now,
        read: true,
        starred: false,
        labels: [],
        attachments: [],
      }
      return { messages: [...others, message], next: draft.id === undefined ? state.next + 1 : state.next }
    }
    case 'discardDraft':
      return { ...state, messages: state.messages.filter((m) => !(m.id === action.id && m.folder === 'drafts')) }
  }
}

/** `ana@example.com, Ben <ben@example.com>`: each address with a name (the part before `@`, capitalized, when none). */
export function parseAddresses(text: string): Person[] {
  return text
    .split(',')
    .map((part) => part.trim())
    .filter((part) => part !== '')
    .map((part) => {
      const named = /^(.*)<([^>]+)>$/.exec(part)
      const email = (named?.[2] ?? part).trim()
      const name = named?.[1]?.trim() || email.split('@')[0]!.replace(/^./, (c) => c.toUpperCase())
      return { name, email }
    })
}

/** One row of a mailbox: a thread, shown by its latest message in that mailbox. */
export interface ThreadSummary {
  threadId: string
  latest: Message
  /** Messages in the conversation (drafts aside). */
  count: number
  unread: boolean
  starred: boolean
  labels: string[]
  attachments: number
}

function inMailbox(m: Message, mailbox: MailboxId): boolean {
  if (mailbox === 'starred') return m.starred && m.folder !== 'trash' && m.folder !== 'drafts'
  if (mailbox.startsWith('label:')) return m.labels.includes(mailbox.slice('label:'.length)) && m.folder !== 'trash' && m.folder !== 'drafts'
  return m.folder === mailbox
}

function matches(m: Message, query: string): boolean {
  const q = query.trim().toLowerCase()
  if (q === '') return true
  return [m.from.name, m.from.email, m.subject, m.body, ...m.to.map((p) => p.name)].some((field) => field.toLowerCase().includes(q))
}

/** A mailbox's threads, latest first; with a query, only those with a message that matches it. */
export function threadsIn(state: MailState, mailbox: MailboxId, query = ''): ThreadSummary[] {
  const byThread = new Map<string, Message[]>()
  for (const m of state.messages) {
    if (!inMailbox(m, mailbox)) continue
    const list = byThread.get(m.threadId)
    if (list === undefined) byThread.set(m.threadId, [m])
    else list.push(m)
  }
  const summaries: ThreadSummary[] = []
  for (const [threadId, shown] of byThread) {
    const conversation = state.messages.filter((m) => m.threadId === threadId && (mailbox === 'drafts' ? m.folder === 'drafts' : m.folder !== 'drafts' && (mailbox === 'trash' || m.folder !== 'trash')))
    if (!conversation.some((m) => matches(m, query))) continue
    const latest = shown.reduce((a, m) => (m.date > a.date ? m : a))
    summaries.push({
      threadId,
      latest,
      count: conversation.length,
      unread: conversation.some((m) => !m.read),
      starred: conversation.some((m) => m.starred),
      labels: [...new Set(conversation.flatMap((m) => m.labels))],
      attachments: conversation.reduce((n, m) => n + m.attachments.length, 0),
    })
  }
  return summaries.sort((a, b) => b.latest.date - a.latest.date)
}

/** A conversation, oldest first: drafts aside, and the Trash's messages only when it is read from the Trash. */
export function thread(state: MailState, threadId: string, fromTrash = false): Message[] {
  return state.messages
    .filter((m) => m.threadId === threadId && m.folder !== 'drafts' && (fromTrash || m.folder !== 'trash'))
    .sort((a, b) => a.date - b.date)
}

/** The number next to a mailbox: unread messages in Inbox, Archive and a label, starred threads, drafts. */
export function counts(state: MailState): Record<string, number> {
  const result: Record<string, number> = { inbox: 0, starred: 0, sent: 0, drafts: 0, archive: 0, trash: 0 }
  for (const label of LABELS) result[`label:${label}`] = 0
  for (const m of state.messages) {
    if (!m.read && (m.folder === 'inbox' || m.folder === 'archive')) result[m.folder]! += 1
    if (m.folder === 'drafts') result.drafts! += 1
    if (!m.read && m.folder !== 'trash') for (const label of m.labels) if (`label:${label}` in result) result[`label:${label}`]! += 1
  }
  result.starred = threadsIn(state, 'starred').length
  return result
}

export interface ComposeParams {
  /** The conversation a reply goes to. */
  replyTo?: string
  /** The draft to go on with. */
  draftId?: string
}

/** What the sheet opens with: a draft as it was saved, a reply to the conversation's last message, or nothing. */
export function startDraft(mail: MailState, params: ComposeParams | undefined): Draft {
  const saved = params?.draftId === undefined ? undefined : mail.messages.find((m) => m.id === params.draftId)
  if (saved !== undefined) {
    // A draft of a reply shares its conversation's id.
    const reply = thread(mail, saved.threadId).length > 0 ? saved.threadId : undefined
    return { id: saved.id, to: saved.to.map((p) => p.email).join(', '), subject: saved.subject, body: saved.body, replyTo: reply }
  }
  if (params?.replyTo !== undefined) {
    const messages = thread(mail, params.replyTo)
    const last = messages[messages.length - 1]
    if (last !== undefined) {
      const to = last.from.email === ME.email ? last.to : [last.from]
      const subject = messages[0]!.subject
      return { to: to.map((p) => p.email).join(', '), subject: subject.startsWith('Re: ') ? subject : `Re: ${subject}`, body: '', replyTo: params.replyTo }
    }
  }
  return { to: '', subject: '', body: '' }
}

/** A store for one app's life: what React subscribes to (MailStore.tsx) and tests drive. */
export interface MailStoreApi {
  getState(): MailState
  dispatch(action: Action): void
  subscribe(listener: () => void): () => void
}

export function createMailStore(initial: MailState): MailStoreApi {
  let state = initial
  const listeners = new Set<() => void>()
  return {
    getState: () => state,
    dispatch(action) {
      const next = reduce(state, action)
      if (next === state) return
      state = next
      for (const listener of listeners) listener()
    },
    subscribe(listener) {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
  }
}

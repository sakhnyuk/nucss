// The mail app's state without the app: the generated content, every action and what the screens read after it, the
// search, and the times a list shows (src/blocks/mail/).
import { describe, expect, test } from 'bun:test'
import { generateMail } from '../src/blocks/mail/data'
import { initials, listTime, messageTime } from '../src/blocks/mail/format'
import { counts, createMailStore, parseAddresses, reduce, startDraft, thread, threadsIn, type MailState } from '../src/blocks/mail/store'

// Friday 5 December 2025, 14:00 local time.
const NOW = new Date(2025, 11, 5, 14, 0).getTime()
const fresh = (): MailState => generateMail(NOW)
const ids = (state: MailState, mailbox: Parameters<typeof threadsIn>[1], query?: string) => threadsIn(state, mailbox, query).map((t) => t.threadId)

describe('content', () => {
  test('36 messages in 25 conversations, six of them with 2 to 4 messages', () => {
    const { messages } = fresh()
    expect(messages).toHaveLength(36)
    const sizes = new Map<string, number>()
    for (const m of messages) sizes.set(m.threadId, (sizes.get(m.threadId) ?? 0) + 1)
    expect(sizes.size).toBe(25)
    const replies = [...sizes.values()].filter((n) => n > 1)
    expect(replies).toHaveLength(6)
    expect(replies.every((n) => n >= 2 && n <= 4)).toBe(true)
  })

  test('the same for the same now, all before it, ids unique', () => {
    expect(generateMail(NOW)).toEqual(generateMail(NOW))
    const { messages } = fresh()
    expect(messages.every((m) => m.date < NOW)).toBe(true)
    expect(new Set(messages.map((m) => m.id)).size).toBe(messages.length)
  })

  test('every mailbox has something, and Inbox has unread mail', () => {
    const state = fresh()
    for (const mailbox of ['inbox', 'starred', 'sent', 'drafts', 'archive', 'trash'] as const) expect(threadsIn(state, mailbox).length).toBeGreaterThan(0)
    expect(counts(state).inbox).toBeGreaterThan(0)
  })
})

describe('reading', () => {
  test('a mailbox lists a conversation once, by its latest message there, latest first', () => {
    const state = fresh()
    const inbox = threadsIn(state, 'inbox')
    expect(new Set(inbox.map((t) => t.threadId)).size).toBe(inbox.length)
    const dates = inbox.map((t) => t.latest.date)
    expect([...dates].sort((a, b) => b - a)).toEqual(dates)
    // The launch thread: 4 messages (one of them mine, in Sent), shown by Maya's latest.
    const launch = inbox.find((t) => t.latest.subject.endsWith('Launch checklist for Thursday'))!
    expect([launch.count, launch.latest.from.name, launch.unread, launch.attachments]).toEqual([4, 'Maya Chen', true, 1])
  })

  test('a conversation, oldest first, with my replies and without drafts', () => {
    const state = fresh()
    const launch = threadsIn(state, 'inbox').find((t) => t.latest.subject.endsWith('Launch checklist for Thursday'))!
    expect(thread(state, launch.threadId).map((m) => m.from.name)).toEqual(['Maya Chen', 'You', 'Diego Alvarez', 'Maya Chen'])
  })

  test('opening a conversation marks it read, and the count follows', () => {
    const state = fresh()
    const before = counts(state).inbox!
    const unread = threadsIn(state, 'inbox').find((t) => t.unread)!
    const unreadInIt = thread(state, unread.threadId).filter((m) => !m.read && m.folder === 'inbox').length
    const after = reduce(state, { type: 'open', threadId: unread.threadId })
    expect(threadsIn(after, 'inbox').find((t) => t.threadId === unread.threadId)!.unread).toBe(false)
    expect(counts(after).inbox).toBe(before - unreadInIt)
  })

  test('search: sender, subject or body, any case; nothing for nonsense', () => {
    const state = fresh()
    expect(ids(state, 'inbox', 'LISBON').length).toBeGreaterThan(0)
    // Nora's own mail, and the hike thread whose body names her.
    const mentions = (id: string) => thread(state, id).some((m) => `${m.from.name} ${m.subject} ${m.body}`.toLowerCase().includes('nora'))
    expect(ids(state, 'inbox', 'nora')).toEqual(ids(state, 'inbox').filter(mentions))
    expect(ids(state, 'inbox', 'nora').length).toBe(3)
    expect(ids(state, 'inbox', 'zzzz')).toEqual([])
    expect(ids(state, 'inbox', '  ')).toEqual(ids(state, 'inbox'))
  })
})

describe('actions', () => {
  test('star: the conversation shows in Starred; again: it no longer does', () => {
    const state = fresh()
    const id = ids(state, 'inbox').find((t) => !ids(state, 'starred').includes(t))!
    const starred = reduce(state, { type: 'star', threadId: id })
    expect(ids(starred, 'starred')).toContain(id)
    expect(counts(starred).starred).toBe(counts(state).starred! + 1)
    expect(ids(reduce(starred, { type: 'star', threadId: id }), 'starred')).not.toContain(id)
  })

  test('archive: out of Inbox, into Archive; my replies stay in Sent', () => {
    const state = fresh()
    const launch = threadsIn(state, 'inbox').find((t) => t.count === 4)!.threadId
    const after = reduce(state, { type: 'archive', threadId: launch })
    expect(ids(after, 'inbox')).not.toContain(launch)
    expect(ids(after, 'archive')).toContain(launch)
    expect(ids(after, 'sent')).toContain(launch)
  })

  test('delete: into Trash, out of every other mailbox; in Trash, gone', () => {
    const state = fresh()
    const launch = threadsIn(state, 'inbox').find((t) => t.count === 4)!.threadId
    const trashed = reduce(state, { type: 'delete', threadId: launch })
    for (const mailbox of ['inbox', 'sent', 'starred', 'label:work'] as const) expect(ids(trashed, mailbox)).not.toContain(launch)
    expect(ids(trashed, 'trash')).toContain(launch)
    const gone = reduce(trashed, { type: 'delete', threadId: launch })
    expect(gone.messages.some((m) => m.threadId === launch)).toBe(false)
  })

  test('send: a new message in Sent; a reply joins its conversation', () => {
    const state = fresh()
    const sent = reduce(state, { type: 'send', draft: { to: 'Ana <ana@mail.example>', subject: 'Hello', body: 'Hi Ana' }, now: NOW })
    const latest = threadsIn(sent, 'sent')[0]!
    expect([latest.latest.subject, latest.latest.to, latest.count]).toEqual(['Hello', [{ name: 'Ana', email: 'ana@mail.example' }], 1])
    const hike = threadsIn(state, 'inbox').find((t) => t.latest.subject.includes('Saturday hike'))!.threadId
    const replied = reduce(state, { type: 'send', draft: { to: 'leo.park@mail.example', subject: 'Re: Saturday hike?', body: 'See you at 8', replyTo: hike }, now: NOW })
    expect(thread(replied, hike).at(-1)!.body).toBe('See you at 8')
    // A known address takes the name the mail has for it.
    expect(thread(replied, hike).at(-1)!.to).toEqual([{ name: 'Leo Park', email: 'leo.park@mail.example' }])
    expect(threadsIn(replied, 'inbox').find((t) => t.threadId === hike)!.count).toBe(4)
  })

  test('send needs a recipient', () => {
    const state = fresh()
    expect(reduce(state, { type: 'send', draft: { to: ' ', subject: 'x', body: 'y' }, now: NOW })).toBe(state)
  })

  test('a closed draft goes to Drafts, saved again in place; an empty one is not kept; sending it takes it out', () => {
    const state = fresh()
    const drafts = counts(state).drafts!
    const saved = reduce(state, { type: 'saveDraft', draft: { to: '', subject: 'Plans', body: '' }, now: NOW })
    expect(counts(saved).drafts).toBe(drafts + 1)
    const draft = threadsIn(saved, 'drafts')[0]!.latest
    const again = reduce(saved, { type: 'saveDraft', draft: { id: draft.id, to: 'nora@mail.example', subject: 'Plans', body: 'Friday?' }, now: NOW + 1 })
    expect(counts(again).drafts).toBe(drafts + 1)
    expect(reduce(state, { type: 'saveDraft', draft: { to: ' ', subject: '', body: '\n' }, now: NOW })).toBe(state)
    const emptied = reduce(again, { type: 'saveDraft', draft: { id: draft.id, to: '', subject: '', body: '' }, now: NOW + 2 })
    expect(counts(emptied).drafts).toBe(drafts)
    const sent = reduce(again, { type: 'send', draft: { id: draft.id, to: 'nora@mail.example', subject: 'Plans', body: 'Friday?' }, now: NOW + 3 })
    expect(counts(sent).drafts).toBe(drafts)
    expect(threadsIn(sent, 'sent')[0]!.latest.subject).toBe('Plans')
  })

  test('Compose starts empty, as a reply to the last message, or as a saved draft (a reply\'s draft still a reply)', () => {
    const state = fresh()
    expect(startDraft(state, undefined)).toEqual({ to: '', subject: '', body: '' })
    const hike = threadsIn(state, 'inbox').find((t) => t.latest.subject.includes('Saturday hike'))!.threadId
    const reply = startDraft(state, { replyTo: hike })
    expect(reply).toEqual({ to: 'leo.park@mail.example', subject: 'Re: Saturday hike?', body: '', replyTo: hike })
    // My own last message: the reply goes to whom I wrote.
    const api = threadsIn(state, 'sent').find((t) => t.latest.subject.includes('API'))!.threadId
    expect(startDraft(state, { replyTo: api }).to).toBe('sam@lumen.example')
    const saved = reduce(state, { type: 'saveDraft', draft: { ...reply, body: 'Count me in' }, now: NOW })
    const draft = threadsIn(saved, 'drafts').find((t) => t.threadId === hike)!.latest
    expect(startDraft(saved, { draftId: draft.id })).toEqual({ id: draft.id, to: 'leo.park@mail.example', subject: 'Re: Saturday hike?', body: 'Count me in', replyTo: hike })
  })

  test('the store tells its listeners after a change, and not after none', () => {
    const store = createMailStore(fresh())
    let calls = 0
    const stop = store.subscribe(() => calls++)
    store.dispatch({ type: 'star', threadId: 't1' })
    store.dispatch({ type: 'send', draft: { to: '', subject: '', body: '' }, now: NOW })
    stop()
    store.dispatch({ type: 'star', threadId: 't1' })
    expect(calls).toBe(1)
  })
})

describe('format', () => {
  const at = (d: number, h: number, m = 0) => new Date(2025, 11, d, h, m).getTime()
  test('today a clock, then Yesterday, a weekday, a date, a date with its year', () => {
    expect(listTime(at(5, 9, 41), NOW)).toBe('9:41')
    expect(listTime(at(4, 23, 5), NOW)).toBe('Yesterday')
    expect(listTime(at(1, 8), NOW)).toBe('Mon')
    expect(listTime(new Date(2025, 10, 20, 8).getTime(), NOW)).toBe('Nov 20')
    expect(listTime(new Date(2024, 10, 28).getTime(), NOW)).toBe('Nov 28, 2024')
    expect(messageTime(at(4, 18, 7), NOW)).toBe('Yesterday, 18:07')
  })

  test('initials', () => {
    expect([initials('Maya Chen'), initials('Bright Smile Clinic'), initials('nora@mail.example'), initials('You')]).toEqual(['MC', 'BS', 'N', 'Y'])
  })

  test('addresses', () => {
    expect(parseAddresses('ana@mail.example, Ben Ito <ben@mail.example>,')).toEqual([
      { name: 'Ana', email: 'ana@mail.example' },
      { name: 'Ben Ito', email: 'ben@mail.example' },
    ])
  })
})

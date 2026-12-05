// Generated conversations: people, a list of chats and their messages. The first chat is a full thread (replies,
// reactions, a photo, a voice note, a poll); the others are short.

export interface Person {
  name: string
  initials: string
  /** One of the avatar hues in chat.css (`.ch-hue-<n>`). */
  hue: number
}

export const people: Record<string, Person> = {
  me: { name: 'You', initials: 'ME', hue: 0 },
  ana: { name: 'Ana Ribeiro', initials: 'AR', hue: 1 },
  tomas: { name: 'Tomás Lima', initials: 'TL', hue: 2 },
  marta: { name: 'Marta Nunes', initials: 'MN', hue: 3 },
  joana: { name: 'Joana Reis', initials: 'JR', hue: 4 },
  club: { name: 'Climbing club', initials: 'CC', hue: 5 },
  studio: { name: 'Studio', initials: 'ST', hue: 2 },
}

export type Message =
  | { kind: 'text'; id: string; from: string; text: string; time: string; reply?: { from: string; text: string }; reactions?: { emoji: string; count: number }[] }
  | { kind: 'photo'; id: string; from: string; caption: string; time: string }
  | { kind: 'voice'; id: string; from: string; seconds: number; time: string }
  | { kind: 'poll'; id: string; from: string; question: string; options: { label: string; votes: number }[]; time: string }

export type Item = Message | { kind: 'day'; id: string; label: string }

export interface Chat {
  id: string
  title: string
  /** Who is in it besides you: one for a direct chat, more for a group. */
  with: string[]
  time: string
  unread?: number
  muted?: boolean
  items: Item[]
}

export const chats: Chat[] = [
  {
    id: 'cabin',
    title: 'Lake cabin',
    with: ['ana', 'tomas'],
    time: '9:41',
    unread: 3,
    items: [
      { kind: 'day', id: 'd1', label: 'Yesterday' },
      { kind: 'text', id: 'm1', from: 'ana', text: 'The cabin by the lake is free from Friday to Sunday.', time: '18:02' },
      { kind: 'text', id: 'm2', from: 'ana', text: 'Who’s in?', time: '18:02' },
      { kind: 'text', id: 'm3', from: 'tomas', text: 'In. I’ll bring the kayak.', time: '18:10' },
      { kind: 'text', id: 'm4', from: 'me', text: 'In! I can drive, there’s room for four.', time: '18:12', reactions: [{ emoji: '👍', count: 2 }] },
      { kind: 'text', id: 'm5', from: 'me', text: 'Leave around five on Friday?', time: '18:12' },
      {
        kind: 'text',
        id: 'm6',
        from: 'ana',
        text: 'Half past five, I finish at five. Pick me up at the station?',
        time: '18:20',
        reply: { from: 'me', text: 'Leave around five on Friday?' },
      },
      { kind: 'day', id: 'd2', label: 'Today' },
      { kind: 'photo', id: 'm7', from: 'tomas', caption: 'Found the view from last year', time: '9:12' },
      { kind: 'voice', id: 'm8', from: 'ana', seconds: 14, time: '9:30' },
      {
        kind: 'poll',
        id: 'm9',
        from: 'ana',
        question: 'Dinner on Saturday?',
        options: [
          { label: 'Grill at the cabin', votes: 1 },
          { label: 'Restaurant in the village', votes: 1 },
          { label: 'Pizza by the water', votes: 0 },
        ],
        time: '9:36',
      },
      { kind: 'text', id: 'm10', from: 'tomas', text: 'Grill gets my vote if someone brings charcoal 🔥', time: '9:41', reactions: [{ emoji: '😂', count: 1 }, { emoji: '🔥', count: 2 }] },
    ],
  },
  {
    id: 'tomas',
    title: 'Tomás Lima',
    with: ['tomas'],
    time: '8:15',
    unread: 1,
    items: [
      { kind: 'day', id: 'd1', label: 'Today' },
      { kind: 'text', id: 't1', from: 'tomas', text: 'Morning! Did the paddles fit in your car last time?', time: '8:14' },
      { kind: 'text', id: 't2', from: 'tomas', text: 'Asking for Friday.', time: '8:15' },
    ],
  },
  {
    id: 'club',
    title: 'Climbing club',
    with: ['club'],
    time: 'Tue',
    muted: true,
    items: [
      { kind: 'day', id: 'd1', label: 'Tuesday' },
      { kind: 'text', id: 'c1', from: 'club', text: 'The wall closes early on Friday: last entry at 19:00.', time: '12:00' },
    ],
  },
  {
    id: 'marta',
    title: 'Marta Nunes',
    with: ['marta'],
    time: 'Mon',
    items: [
      { kind: 'day', id: 'd1', label: 'Monday' },
      { kind: 'text', id: 'n1', from: 'me', text: 'Table for four at seven, booked.', time: '17:40' },
      { kind: 'text', id: 'n2', from: 'marta', text: 'Thanks! See you at seven.', time: '17:42' },
    ],
  },
  {
    id: 'studio',
    title: 'Studio',
    with: ['studio', 'joana'],
    time: 'Sun',
    items: [
      { kind: 'day', id: 'd1', label: 'Sunday' },
      { kind: 'text', id: 's1', from: 'joana', text: 'Draft three of the poster is up, the title is bigger now.', time: '21:05' },
    ],
  },
]

/** A list row's last line: the newest message as text. */
export function preview(chat: Chat): string {
  const last = [...chat.items].reverse().find((i): i is Message => i.kind !== 'day')
  if (last === undefined) return ''
  const who = last.from === 'me' ? 'You: ' : chat.with.length > 1 ? `${people[last.from]!.name.split(' ')[0]!}: ` : ''
  switch (last.kind) {
    case 'text':
      return who + last.text
    case 'photo':
      return `${who}Photo`
    case 'voice':
      return `${who}Voice message`
    case 'poll':
      return `${who}Poll: ${last.question}`
  }
}

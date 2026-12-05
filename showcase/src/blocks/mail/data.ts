// The mail app's content: 36 messages in 25 conversations, six of them with replies, dated relative to `now`. Made
// up for the showcase (people, companies and addresses on the reserved `.example` domain).
import { ME, type Attachment, type Folder, type MailState, type Message, type Person } from './store'

const people = {
  maya: { name: 'Maya Chen', email: 'maya@lumen.example' },
  diego: { name: 'Diego Alvarez', email: 'diego@lumen.example' },
  priya: { name: 'Priya Nair', email: 'priya@lumen.example' },
  sam: { name: 'Sam Okafor', email: 'sam@lumen.example' },
  hana: { name: 'Hana Sato', email: 'hana@lumen.example' },
  daniel: { name: 'Daniel Ross', email: 'daniel@fernlaw.example' },
  leo: { name: 'Leo Park', email: 'leo.park@mail.example' },
  nora: { name: 'Nora Lind', email: 'nora@mail.example' },
  iris: { name: 'Iris Moreau', email: 'iris.moreau@mail.example' },
  atlas: { name: 'Atlas Travel', email: 'trips@atlas.example' },
  fern: { name: 'Studio Fern', email: 'billing@studiofern.example' },
  kite: { name: 'Kite Bank', email: 'statements@kitebank.example' },
  harbor: { name: 'Harbor Goods', email: 'orders@harbor.example' },
  pulse: { name: 'Pulse', email: 'digest@pulse.example' },
  accounts: { name: 'Accounts', email: 'no-reply@accounts.example' },
  clinic: { name: 'Bright Smile Clinic', email: 'hello@brightsmile.example' },
  prize: { name: 'Rewards Center', email: 'winner@rewards.example' },
  agent: { name: 'Homes by Vale', email: 'viewings@vale.example' },
} satisfies Record<string, Person>

type Who = keyof typeof people | 'me'

interface Note {
  from: Who
  /** Recipients of a message I write (default: the thread's first sender). */
  to?: Who[]
  /** How long ago: `35m`, `5h`, `3d4h`. */
  ago: string
  body: string
  unread?: boolean
  attachments?: Attachment[]
}

interface Spec {
  subject: string
  labels?: string[]
  starred?: boolean
  /** Where the thread's received messages are (default inbox); mine are in Sent unless it is Trash or Drafts. */
  folder?: Folder
  notes: Note[]
}

const specs: Spec[] = [
  {
    subject: 'Launch checklist for Thursday',
    labels: ['work'],
    notes: [
      { from: 'maya', ago: '3d2h', body: "Hi all, here's where we are for Thursday. Copy is final, the landing page is in review, and the press note goes out at 9:00. Can everyone check their items by tomorrow noon?" },
      { from: 'me', to: ['maya', 'diego'], ago: '2d5h', body: "Thanks Maya. The onboarding emails are scheduled; I'll send a test batch tonight. One open question: do we keep the waitlist form live after launch?" },
      { from: 'diego', ago: '1d3h', body: "Waitlist: let's keep it for a week and then redirect to sign-up. I'll take care of the redirect. Screenshots for the store listing are done." },
      { from: 'maya', ago: '35m', unread: true, body: "Final plan attached. Only the status page is left — Diego, can you confirm it's ready? Otherwise we're good to go.", attachments: [{ name: 'launch-plan.pdf', size: '240 KB' }] },
    ],
  },
  {
    subject: 'Saturday hike?',
    labels: ['personal'],
    notes: [
      { from: 'leo', ago: '2d6h', body: 'The weather looks perfect for Saturday. Ridge trail, start at 8? I can drive if you bring snacks.' },
      { from: 'me', ago: '2d4h', body: "I'm in! 8 works. I'll bring sandwiches and the good trail mix." },
      { from: 'leo', ago: '2h', unread: true, body: "Great. Nora wants to join too, so we'll pick her up on the way. Don't forget a jacket, it's windy at the top." },
    ],
  },
  {
    subject: 'Your trip to Lisbon: itinerary',
    labels: ['travel'],
    starred: true,
    notes: [
      { from: 'atlas', ago: '5d3h', body: 'Your booking is confirmed. Flights, hotel and the airport transfer are in the itinerary below. Have a wonderful trip!', attachments: [{ name: 'itinerary.pdf', size: '180 KB' }] },
      { from: 'me', ago: '4d8h', body: 'Hello, could I add a late checkout on the last day? Our flight leaves in the evening.' },
      { from: 'atlas', ago: '4d2h', body: "Done: late checkout until 16:00 is added at no charge. You'll find the updated itinerary in your account." },
    ],
  },
  {
    subject: 'Invoice #2041',
    labels: ['finance'],
    notes: [
      { from: 'fern', ago: '6d5h', body: 'Please find attached the invoice for the illustrations delivered in November. Payment is due within 30 days.', attachments: [{ name: 'invoice-2041.pdf', size: '64 KB' }] },
      { from: 'me', ago: '6d1h', body: 'Thank you, received. It goes out with this week\'s payments.' },
    ],
  },
  {
    subject: 'Design review notes',
    labels: ['work'],
    folder: 'archive',
    notes: [
      { from: 'priya', ago: '12d4h', body: 'Notes from today: the settings screen needs fewer toggles, the empty states should explain the next step, and the color of the primary button is too close to the links.' },
      { from: 'me', ago: '11d7h', body: "Agreed on all three. I'll group the toggles and draft the empty states. Can you share the contrast numbers for the button?" },
      { from: 'priya', ago: '11d2h', body: 'Sure: 3.9:1 today, we want 4.5:1 at least. A darker shade of the same blue gets us there.' },
    ],
  },
  {
    subject: 'Q4 roadmap draft',
    labels: ['work'],
    notes: [
      { from: 'sam', ago: '20h', body: 'First draft of the Q4 roadmap is up. Three themes: speed, sharing and offline. Comments welcome before Friday.' },
      { from: 'hana', ago: '3h', unread: true, body: 'Looks good. I would move offline to Q1: it needs the sync rewrite first. Happy to talk it through tomorrow.' },
    ],
  },
  { subject: 'Your weekly summary', notes: [{ from: 'pulse', ago: '6h', body: 'You closed 14 tasks this week, 3 more than last week. Your busiest day was Tuesday. Keep it up!' }] },
  { subject: 'Coffee next week?', labels: ['personal'], notes: [{ from: 'nora', ago: '1h', unread: true, body: "It's been too long! Are you free Tuesday or Wednesday morning? There's a new place by the river I want to try." }] },
  { subject: 'Your order has shipped', labels: ['personal'], notes: [{ from: 'harbor', ago: '1d2h', body: 'Good news: your order #88213 is on its way. It should arrive on Monday. You can follow it with the tracking link in your account.' }] },
  { subject: 'Your November statement is ready', labels: ['finance'], notes: [{ from: 'kite', ago: '3d', unread: true, body: 'Your statement for November is now available. Sign in to the app to view it.' }] },
  {
    subject: 'Photos from the weekend',
    labels: ['personal'],
    notes: [{ from: 'iris', ago: '4d5h', body: 'Here are the best ones from the lake. The one with the boat is my favourite!', attachments: [{ name: 'lake-1.jpg', size: '2.1 MB' }, { name: 'lake-2.jpg', size: '1.8 MB' }, { name: 'boat.jpg', size: '2.4 MB' }] }],
  },
  {
    subject: 'Contract renewal',
    labels: ['work'],
    starred: true,
    notes: [{ from: 'daniel', ago: '8d3h', body: 'The renewal draft is attached. The only change is the notice period, from 60 to 30 days. Let me know if you would like to discuss it.', attachments: [{ name: 'renewal-draft.docx', size: '48 KB' }] }],
  },
  { subject: 'Welcome to the team!', labels: ['work'], notes: [{ from: 'priya', ago: '20d', body: "Welcome aboard! Your laptop is ready at the front desk. Lunch on Friday is on us, and I'll walk you through the design system on Monday." }] },
  { subject: 'Check-in is open for your flight', labels: ['travel'], notes: [{ from: 'atlas', ago: '7h', unread: true, body: 'Check-in for your flight to Lisbon is now open. Choose your seat and get your boarding pass in the app.' }] },
  { subject: 'Book club: next pick', labels: ['personal'], notes: [{ from: 'nora', ago: '9d2h', body: "We voted: next month is a mystery novel. Bring two suggestions and we'll pick on Thursday." }] },
  { subject: 'New sign-in to your account', notes: [{ from: 'accounts', ago: '2d1h', unread: true, body: "We noticed a new sign-in from a browser on macOS. If this was you, there's nothing to do. If not, change your password." }] },
  { subject: 'Reminder: appointment on Wednesday', labels: ['personal'], notes: [{ from: 'clinic', ago: '1d6h', body: 'This is a reminder of your appointment on Wednesday at 10:30. Reply to this email if you need to reschedule.' }] },
  { subject: 'Your receipt', labels: ['finance'], folder: 'archive', notes: [{ from: 'harbor', ago: '30d', body: 'Thank you for your purchase. Your receipt for order #87120 is attached.', attachments: [{ name: 'receipt-87120.pdf', size: '32 KB' }] }] },
  { subject: 'Offsite photos', labels: ['work'], folder: 'archive', notes: [{ from: 'diego', ago: '25d', body: 'All the photos from the offsite are in the shared folder. Some great ones of the cooking class.' }] },
  { subject: 'Last chance: 40% off everything', folder: 'trash', notes: [{ from: 'harbor', ago: '3d5h', body: 'Our biggest sale of the year ends tonight. Everything is 40% off, no code needed.' }] },
  { subject: "You've been selected!", folder: 'trash', notes: [{ from: 'prize', ago: '10d', body: 'Congratulations! You have been selected for an exclusive reward. Claim it within 24 hours.' }] },
  { subject: 'Quick question about the API', labels: ['work'], notes: [{ from: 'me', to: ['sam'], ago: '3h20m', body: 'Hi Sam, does the new endpoint return the items in a stable order? I want to page through them without duplicates.' }] },
  { subject: 'Dinner on Friday', labels: ['personal'], notes: [{ from: 'me', to: ['iris'], ago: '2d2h', body: 'Still on for Friday? I booked a table for four at 19:30.' }] },
  { subject: 'Notes for the 1:1', folder: 'drafts', notes: [{ from: 'me', to: ['priya'], ago: '1h10m', body: 'Topics: onboarding feedback, the empty states, time off in January' }] },
  { subject: 'Apartment viewing', folder: 'drafts', notes: [{ from: 'me', to: ['agent'], ago: '2d3h', body: 'Hello, I would like to see the apartment on Elm Street. Would Saturday morning work for' }] },
]

function ago(text: string): number {
  const units = { m: 60_000, h: 3_600_000, d: 86_400_000 }
  const parts = /(\d+)([mhd])/g
  let ms = 0
  for (let part = parts.exec(text); part !== null; part = parts.exec(text)) ms += Number(part[1]) * units[part[2] as keyof typeof units]
  return ms
}

const person = (who: Who): Person => (who === 'me' ? ME : people[who])

/** The app's mail at `now`: the same messages for the same `now`. */
export function generateMail(now: number): MailState {
  const messages: Message[] = []
  specs.forEach((spec, t) => {
    const threadId = `t${t + 1}`
    const first = spec.notes.find((n) => n.from !== 'me')?.from
    spec.notes.forEach((note, i) => {
      const mine = note.from === 'me'
      const folder: Folder = spec.folder === 'drafts' || spec.folder === 'trash' ? spec.folder : mine ? 'sent' : (spec.folder ?? 'inbox')
      const to = mine ? (note.to ?? (first === undefined ? [] : [first])).map(person) : [ME]
      messages.push({
        id: `m${messages.length + 1}`,
        threadId,
        folder,
        from: person(note.from),
        to,
        subject: i === 0 ? spec.subject : `Re: ${spec.subject}`,
        body: note.body,
        date: now - ago(note.ago),
        read: note.unread !== true,
        starred: spec.starred === true && i === spec.notes.length - 1,
        labels: spec.labels ?? [],
        attachments: note.attachments ?? [],
      })
    })
  })
  return { messages, next: messages.length + 1 }
}

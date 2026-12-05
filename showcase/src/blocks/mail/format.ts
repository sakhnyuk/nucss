// Times as a mail list shows them, relative to now: "9:41" today, "Yesterday", the weekday within a week, "Nov 28"
// this year, "Nov 28, 2025" before. Written out rather than through `Intl`, whose data the app doesn't rely on.

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']
const DAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat']
const DAY = 24 * 60 * 60 * 1000

function startOfDay(t: number): number {
  const d = new Date(t)
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime()
}

/** 24-hour clock without a leading zero on the hour: "9:41", "14:05". */
export function clock(t: number): string {
  const d = new Date(t)
  return `${d.getHours()}:${String(d.getMinutes()).padStart(2, '0')}`
}

/** The time of a row in a mailbox. */
export function listTime(t: number, now: number): string {
  const days = Math.round((startOfDay(now) - startOfDay(t)) / DAY)
  const d = new Date(t)
  if (days <= 0) return clock(t)
  if (days === 1) return 'Yesterday'
  if (days < 7) return DAYS[d.getDay()]!
  const date = `${MONTHS[d.getMonth()]} ${d.getDate()}`
  return d.getFullYear() === new Date(now).getFullYear() ? date : `${date}, ${d.getFullYear()}`
}

/** The time in a message's header: the list's form, with the clock when it is not today. */
export function messageTime(t: number, now: number): string {
  const day = listTime(t, now)
  return day.includes(':') ? day : `${day}, ${clock(t)}`
}

/** Initials for an avatar: "Ana Pereira" → "AP", "ana@example.com" → "A". */
export function initials(name: string): string {
  const words = (name.includes('@') ? name.split('@')[0]! : name).split(/[\s._-]+/).filter((w) => w !== '')
  return words
    .slice(0, 2)
    .map((w) => w[0]!.toUpperCase())
    .join('')
}

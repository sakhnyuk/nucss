// A generated week: each day's events (start and end in hours of the day), all-day items, and the time now.

export type Hue = 'blue' | 'green' | 'amber' | 'rose' | 'violet'

export interface DayEvent {
  id: string
  title: string
  place?: string
  start: number
  end: number
  hue: Hue
  /** A block of time kept free: drawn hatched. */
  focus?: boolean
}

export interface Day {
  name: string
  date: number
  allDay: { title: string; hue: Hue }[]
  events: DayEvent[]
}

export const month = 'May 2026'
export const today = 3
/** Now, in hours of today. */
export const now = 13 + 20 / 60

const e = (id: string, title: string, start: number, end: number, hue: Hue, place?: string, focus?: boolean): DayEvent => ({ id, title, start, end, hue, place, focus })

export const week: Day[] = [
  { name: 'Mon', date: 11, allDay: [], events: [e('m1', 'Planning', 9, 10, 'blue', 'Room 2'), e('m2', 'Gym', 18, 19, 'green')] },
  { name: 'Tue', date: 12, allDay: [{ title: 'Out of office', hue: 'amber' }], events: [] },
  {
    name: 'Wed',
    date: 13,
    allDay: [],
    events: [e('w1', 'Stand-up', 9, 9.5, 'blue'), e('w2', 'Focus: copy', 10, 12, 'blue', undefined, true), e('w3', 'Dinner, Marta', 19, 21, 'rose', 'Rua Nova 12')],
  },
  {
    name: 'Thu',
    date: 14,
    allDay: [
      { title: 'Ana’s birthday', hue: 'rose' },
      { title: 'Trip: Lisbon', hue: 'amber' },
    ],
    events: [
      e('t1', 'Run by the river', 7.5, 8.25, 'green'),
      e('t2', 'Stand-up', 9, 9.5, 'blue', 'Room 2'),
      e('t3', 'Design review', 9, 10.5, 'violet', 'Studio'),
      e('t4', 'Call with Tomás', 9.75, 10.25, 'amber'),
      e('t5', 'Focus: poster layout', 11, 13, 'blue', undefined, true),
      e('t6', 'Lunch with Ana', 12.5, 13.5, 'rose', 'Market Hall'),
      e('t7', 'Dentist', 14, 15, 'amber', 'Clinic, 3rd floor'),
      e('t8', '1:1 with Marta', 15.5, 16, 'violet'),
      e('t9', 'Workshop prep', 15.5, 17, 'green', 'Studio'),
      e('t10', 'Pick up parcel', 15.75, 16.25, 'rose'),
      e('t11', 'Climbing', 18.5, 20, 'green', 'North wall'),
    ],
  },
  { name: 'Fri', date: 15, allDay: [], events: [e('f1', 'Stand-up', 9, 9.5, 'blue'), e('f2', 'Train to the coast', 17, 19.5, 'amber', 'Platform 4')] },
  { name: 'Sat', date: 16, allDay: [{ title: 'Lake cabin', hue: 'green' }], events: [] },
  { name: 'Sun', date: 17, allDay: [{ title: 'Lake cabin', hue: 'green' }], events: [e('s1', 'Drive home', 16, 18.5, 'green')] },
]

/** "9:45" from 9.75. */
export function clock(h: number): string {
  const hours = Math.floor(h)
  const minutes = Math.round((h - hours) * 60)
  return `${String(hours)}:${String(minutes).padStart(2, '0')}`
}

/**
 * Overlapping events side by side: events that overlap, directly or through others, form a cluster; each takes the
 * first column free at its start, and the cluster's columns share the width.
 */
export function columns(events: DayEvent[]): Map<string, { column: number; of: number }> {
  const sorted = [...events].sort((a, b) => a.start - b.start || b.end - a.end)
  const out = new Map<string, { column: number; of: number }>()
  let cluster: DayEvent[] = []
  let ends: number[] = []
  let clusterEnd = -Infinity
  const close = () => {
    for (const ev of cluster) out.set(ev.id, { column: out.get(ev.id)!.column, of: ends.length })
    cluster = []
    ends = []
  }
  for (const ev of sorted) {
    if (ev.start >= clusterEnd) close()
    let column = ends.findIndex((end) => end <= ev.start)
    if (column === -1) column = ends.push(ev.end) - 1
    else ends[column] = ev.end
    out.set(ev.id, { column, of: 0 })
    cluster.push(ev)
    clusterEnd = Math.max(clusterEnd === -Infinity ? ev.end : clusterEnd, ev.end)
  }
  close()
  return out
}

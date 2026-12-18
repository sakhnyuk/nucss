// A day planner drawn in CSS (day.css): a week strip, all-day chips, and a timeline whose hour lines are one
// repeating gradient. Events are placed from their times (`layout`: top and height) and overlapping ones share the
// width in columns; each event is a size container, so a narrow or short one drops its time and place by
// `@container`. Tints come from `color-mix()`: an event's fill, its edge and its text from one hue, past events pulled
// toward gray. A focus block is hatched. Generated data (data.ts).
import { useSafeAreaInsets } from 'nitro-ui-renderer'
import { ScrollView, Text, View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Pressable } from '../../kit/pressable'
import { SourceRow } from '../app'
import { clock, columns, month, now, today, week, type DayEvent } from './data'
import './day.css'

/** The timeline's first and last hour, and the height of an hour in px. */
const FIRST = 7
const LAST = 22
const HOUR = 64

const weekday: Record<string, string> = { Mon: 'Monday', Tue: 'Tuesday', Wed: 'Wednesday', Thu: 'Thursday', Fri: 'Friday', Sat: 'Saturday', Sun: 'Sunday' }

/** A percentage for an inline `layout` value. */
const pc = (n: number): `${number}%` => `${n}%`

function Event({ event, column, of, past, selected, onPress }: { event: DayEvent; column: number; of: number; past: boolean; selected: boolean; onPress: () => void }) {
  return (
    <Pressable
      className={`dy-event dy-h-${event.hue}${event.focus === true ? ' dy-focus' : ''}`}
      data-past={past ? '' : undefined}
      data-selected={selected ? '' : undefined}
      onPress={onPress}
      layout={{ top: (event.start - FIRST) * HOUR + 1, height: (event.end - event.start) * HOUR - 2, left: pc((column / of) * 100), width: pc(100 / of) }}
    >
      <View className="dy-event-body">
        <Text className="dy-event-title">{event.title}</Text>
        <Text className="dy-event-time">{`${clock(event.start)} – ${clock(event.end)}`}</Text>
        {event.place === undefined ? null : <Text className="dy-event-place">{event.place}</Text>}
      </View>
    </Pressable>
  )
}

export function DayPlanner() {
  const [day, setDay] = useState(today)
  const [selected, setSelected] = useState<string | undefined>(undefined)
  const shown = week[day]!
  const cols = columns(shown.events)
  const hours = Array.from({ length: LAST - FIRST }, (_, i) => FIRST + i)
  return (
    <View className="dy">
      <View className="dy-head">
        <Text className="dy-month">{month}</Text>
        <Text className="dy-title">{`${weekday[shown.name]!}, ${String(shown.date)} May`}</Text>
      </View>
      <View className="dy-week">
        {week.map((d, i) => (
          <Pressable key={d.name} className="dy-weekday" data-selected={i === day ? '' : undefined} data-today={i === today ? '' : undefined} onPress={() => setDay(i)}>
            <Text className="dy-weekday-name">{d.name}</Text>
            <View className="dy-weekday-date">
              <Text className="dy-weekday-number">{String(d.date)}</Text>
            </View>
            <View className="dy-dots">
              {[...new Set([...d.allDay, ...d.events].map((x) => x.hue))].slice(0, 3).map((hue) => (
                <View key={hue} className={`dy-dot dy-h-${hue}`} />
              ))}
            </View>
          </Pressable>
        ))}
      </View>
      {shown.allDay.length === 0 ? null : (
        <View className="dy-allday">
          {shown.allDay.map((a) => (
            <View key={a.title} className={`dy-chip dy-h-${a.hue}`}>
              <Text className="dy-chip-text">{a.title}</Text>
            </View>
          ))}
        </View>
      )}
      <View className="dy-timeline">
        <View className="dy-gutter">
          {hours.map((h) => (
            <Text key={h} className="dy-hour">{`${String(h).padStart(2, '0')}:00`}</Text>
          ))}
        </View>
        <View className="dy-track" layout={{ height: (LAST - FIRST) * HOUR }}>
          {shown.events.map((ev) => {
            const c = cols.get(ev.id)!
            return (
              <Event
                key={ev.id}
                event={ev}
                column={c.column}
                of={c.of}
                past={day < today || (day === today && ev.end <= now)}
                selected={selected === ev.id}
                onPress={() => setSelected((s) => (s === ev.id ? undefined : ev.id))}
              />
            )
          })}
          {shown.events.length === 0 ? (
            <View className="dy-free">
              <Text className="dy-free-text">Nothing planned</Text>
            </View>
          ) : null}
          {day === today ? (
            <View className="dy-now" layout={{ top: (now - FIRST) * HOUR }}>
              <View className="dy-now-dot" />
              <View className="dy-now-line" />
            </View>
          ) : null}
        </View>
      </View>
    </View>
  )
}

/** The app's screen: the planner, then the Source row. */
export function DayApp() {
  const insets = useSafeAreaInsets()
  return (
    <View className="dy-screen" layout={{ paddingTop: insets.top }}>
      <ScrollView className="dy-scroll">
        <DayPlanner />
        <View className="dy-source">
          <SourceRow app="day" />
        </View>
      </ScrollView>
    </View>
  )
}

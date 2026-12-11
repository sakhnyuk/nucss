import React, { useState } from 'react';
import { ScrollView, Text, View } from 'react-native';
import { CssPressable } from '../../../components/CssPressable';
import { clock, columns, month, now, today, week, type DayEvent } from './data';
import './day.css';

const FIRST = 7;
const LAST = 22;
const HOUR = 64;

const weekday: Record<string, string> = {
  Mon: 'Monday',
  Tue: 'Tuesday',
  Wed: 'Wednesday',
  Thu: 'Thursday',
  Fri: 'Friday',
  Sat: 'Saturday',
  Sun: 'Sunday',
};

const pc = (n: number): `${number}%` => `${n}%`;

function Event({
  event,
  column,
  of,
  past,
  selected,
  onPress,
}: {
  event: DayEvent;
  column: number;
  of: number;
  past: boolean;
  selected: boolean;
  onPress: () => void;
}) {
  return (
    <CssPressable
      className={`dy-event dy-h-${event.hue}${event.focus === true ? ' dy-focus' : ''}`}
      data-past={past ? '' : undefined}
      data-selected={selected ? '' : undefined}
      onPress={onPress}
      style={{
        top: (event.start - FIRST) * HOUR + 1,
        height: (event.end - event.start) * HOUR - 2,
        left: pc((column / of) * 100),
        width: pc(100 / of),
      }}
    >
      <View className="dy-event-body">
        <Text className="dy-event-title">{event.title}</Text>
        <Text className="dy-event-time">{`${clock(event.start)} – ${clock(event.end)}`}</Text>
        {event.place === undefined ? null : <Text className="dy-event-place">{event.place}</Text>}
      </View>
    </CssPressable>
  );
}

export function DayScreen() {
  const [day, setDay] = useState(today);
  const [selected, setSelected] = useState<string | undefined>(undefined);
  const shown = week[day]!;
  const cols = columns(shown.events);
  const hours = Array.from({ length: LAST - FIRST }, (_, i) => FIRST + i);

  return (
    <View className="dy-screen">
      <ScrollView
        className="dy-scroll"
        contentInsetAdjustmentBehavior="automatic"
        contentContainerStyle={{ paddingBottom: 96 }}
      >
        <View className="dy">
          <View className="dy-head">
            <Text className="dy-month">{month}</Text>
            <Text className="dy-title">{`${weekday[shown.name]!}, ${String(shown.date)} May`}</Text>
          </View>
          <View className="dy-week">
            {week.map((d, i) => (
              <CssPressable
                key={d.name}
                className="dy-weekday"
                data-selected={i === day ? '' : undefined}
                data-today={i === today ? '' : undefined}
                onPress={() => setDay(i)}
              >
                <Text className="dy-weekday-name">{d.name}</Text>
                <View className="dy-weekday-date">
                  <Text className="dy-weekday-number">{String(d.date)}</Text>
                </View>
                <View className="dy-dots">
                  {[...new Set([...d.allDay, ...d.events].map((x) => x.hue))]
                    .slice(0, 3)
                    .map((hue) => (
                      <View key={hue} className={`dy-dot dy-h-${hue}`} />
                    ))}
                </View>
              </CssPressable>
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
            <View className="dy-track" style={{ height: (LAST - FIRST) * HOUR }}>
              {shown.events.map((ev) => {
                const c = cols.get(ev.id)!;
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
                );
              })}
              {shown.events.length === 0 ? (
                <View className="dy-free">
                  <Text className="dy-free-text">Nothing planned</Text>
                </View>
              ) : null}
              {day === today ? (
                <View className="dy-now" style={{ top: (now - FIRST) * HOUR }}>
                  <View className="dy-now-dot" />
                  <View className="dy-now-line" />
                </View>
              ) : null}
            </View>
          </View>
        </View>
      </ScrollView>
    </View>
  );
}

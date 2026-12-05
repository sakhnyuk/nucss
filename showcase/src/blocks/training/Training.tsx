// A training summary drawn in CSS (training.css): a 270° gauge of three nested arcs (effort, rest, move), each a
// conic gradient cut to a ring by a radial mask, with round caps placed on the ring from the value; the arcs swing in
// by `@starting-style`. Below: a week of effort as bars, heart-rate zones as one segmented bar, a grid of stats and
// recent sessions. A conic gradient's angle can't come from data inline (FINDINGS #5), so today's arcs are written
// in the CSS; positions from data (caps, bars, zones) are `layout` values. Generated data.
import { useSafeAreaInsets } from 'nitro-ui-renderer'
import { ScrollView, Text, View } from '@nucss/core'
import { SourceRow } from '../app'
import { BlockIcon, type BlockIconName } from '../icons'
import './training.css'

/** A percentage for an inline `layout` value. */
const pc = (n: number): `${number}%` => `${n}%`

/** The gauge's rings: radius (px) and today's value (share of the 270° arc). training.css draws the same values. */
const rings = [
  { id: 'effort', label: 'Effort', value: 0.72, detail: '72 of 100', r: 130 },
  { id: 'rest', label: 'Rest', value: 0.58, detail: '7 h 12 m', r: 104 },
  { id: 'move', label: 'Move', value: 0.86, detail: '8,640 steps', r: 78 },
] as const

/** A ring's width (px) and where its arc starts: 225° clockwise from the top, the gauge's lower left. */
const WIDTH = 20
const START = 225

/** The center of a cap at `turn` of the arc on a ring of radius r, in the ring box's px. */
function cap(r: number, turn: number) {
  const a = ((START + turn * 270) * Math.PI) / 180
  const d = r - WIDTH / 2
  return { left: r + d * Math.sin(a) - WIDTH / 2, top: r - d * Math.cos(a) - WIDTH / 2 }
}

const week = [
  { day: 'M', effort: 54 },
  { day: 'T', effort: 81 },
  { day: 'W', effort: 38 },
  { day: 'T', effort: 66 },
  { day: 'F', effort: 92 },
  { day: 'S', effort: 45 },
  { day: 'S', effort: 72, today: true },
]

const zones = [
  { id: 'z1', label: 'Easy', minutes: 34 },
  { id: 'z2', label: 'Steady', minutes: 41 },
  { id: 'z3', label: 'Tempo', minutes: 22 },
  { id: 'z4', label: 'Hard', minutes: 11 },
  { id: 'z5', label: 'Max', minutes: 4 },
]

const stats: { icon: BlockIconName; label: string; value: string; unit: string; status: string; tone: 'good' | 'ok' | 'low' }[] = [
  { icon: 'heart-pulse', label: 'Resting HR', value: '52', unit: 'bpm', status: 'Usual', tone: 'ok' },
  { icon: 'activity', label: 'HRV', value: '64', unit: 'ms', status: 'Above usual', tone: 'good' },
  { icon: 'moon', label: 'Sleep', value: '7:12', unit: 'h', status: 'Short', tone: 'low' },
  { icon: 'flame', label: 'Streak', value: '12', unit: 'days', status: 'Best this year', tone: 'good' },
]

const sessions: { icon: BlockIconName; name: string; detail: string; hue: 'effort' | 'rest' | 'move'; bars: number[] }[] = [
  { icon: 'bike', name: 'Evening ride', detail: 'Today · 48 min · 21.4 km', hue: 'effort', bars: [30, 55, 80, 65, 90, 45] },
  { icon: 'footprints', name: 'Lunch walk', detail: 'Today · 32 min · 2.9 km', hue: 'move', bars: [40, 45, 50, 42, 48, 44] },
  { icon: 'dumbbell', name: 'Strength', detail: 'Yesterday · 40 min', hue: 'effort', bars: [70, 20, 75, 25, 80, 30] },
  { icon: 'timer', name: 'Mobility', detail: 'Thu · 15 min', hue: 'rest', bars: [20, 25, 22, 28, 24, 20] },
]

export function Training() {
  const zoneTotal = zones.reduce((n, z) => n + z.minutes, 0)
  return (
    <View className="tr">
      <View className="tr-gauge-card">
        <View className="tr-gauge">
          {rings.map((ring) => {
            const start = cap(ring.r, 0)
            const end = cap(ring.r, ring.value)
            const trackEnd = cap(ring.r, 1)
            return (
              <View key={ring.id} className={`tr-ring tr-ring-${ring.id}`}>
                <View className="tr-track" />
                <View className="tr-cap tr-cap-track" layout={{ left: trackEnd.left, top: trackEnd.top }} />
                <View className="tr-arc" />
                <View className="tr-cap tr-cap-start" layout={{ left: start.left, top: start.top }} />
                <View className="tr-cap tr-cap-end" layout={{ left: end.left, top: end.top }} />
              </View>
            )
          })}
          <View className="tr-center">
            <Text className="tr-score">72</Text>
            <Text className="tr-score-label">Training load</Text>
            <Text className="tr-score-status">Balanced</Text>
          </View>
        </View>
        <View className="tr-legend">
          {rings.map((ring) => (
            <View key={ring.id} className={`tr-legend-item tr-hue-${ring.id}`}>
              <View className="tr-legend-dot" />
              <Text className="tr-legend-label">{ring.label}</Text>
              <Text className="tr-legend-value">{ring.detail}</Text>
            </View>
          ))}
        </View>
      </View>

      <View className="tr-section">
        <Text className="tr-section-title">Effort this week</Text>
        <View className="tr-card">
          <View className="tr-bars">
            {week.map((d, i) => (
              <View key={String(i)} className="tr-bar-col" data-today={d.today === true ? '' : undefined}>
                <View className="tr-bar-slot">
                  <View className="tr-bar" layout={{ height: pc(d.effort) }} />
                </View>
                <Text className="tr-bar-day">{d.day}</Text>
              </View>
            ))}
          </View>
        </View>
      </View>

      <View className="tr-section">
        <Text className="tr-section-title">Heart-rate zones</Text>
        <View className="tr-card">
          <View className="tr-zones">
            {zones.map((z) => (
              <View key={z.id} className={`tr-zone tr-${z.id}`} layout={{ width: pc((z.minutes / zoneTotal) * 100) }} />
            ))}
          </View>
          <View className="tr-zone-legend">
            {zones.map((z) => (
              <View key={z.id} className="tr-zone-item">
                <View className={`tr-zone-dot tr-${z.id}`} />
                <Text className="tr-zone-label">{z.label}</Text>
                <Text className="tr-zone-minutes">{`${String(z.minutes)}′`}</Text>
              </View>
            ))}
          </View>
        </View>
      </View>

      <View className="tr-grid">
        {stats.map((s) => (
          <View key={s.label} className="tr-stat">
            <View className="tr-stat-head">
              <BlockIcon name={s.icon} className="tr-stat-icon" />
              <Text className="tr-stat-label">{s.label}</Text>
            </View>
            <Text className="tr-stat-value">
              {s.value}
              <Text className="tr-stat-unit">{` ${s.unit}`}</Text>
            </Text>
            <Text className="tr-stat-status" data-tone={s.tone}>{s.status}</Text>
          </View>
        ))}
      </View>

      <View className="tr-section">
        <Text className="tr-section-title">Recent sessions</Text>
        <View className="tr-card tr-sessions">
          {sessions.map((s) => (
            <View key={s.name} className={`tr-session tr-hue-${s.hue}`}>
              <View className="tr-session-icon">
                <BlockIcon name={s.icon} className="tr-session-glyph" />
              </View>
              <View className="tr-session-text">
                <Text className="tr-session-name">{s.name}</Text>
                <Text className="tr-session-detail">{s.detail}</Text>
              </View>
              <View className="tr-spark">
                {s.bars.map((h, i) => (
                  <View key={String(i)} className="tr-spark-bar" layout={{ height: pc(h) }} />
                ))}
              </View>
            </View>
          ))}
        </View>
      </View>
    </View>
  )
}

/** The app's screen: the summary, then the Source row. */
export function TrainingApp() {
  const insets = useSafeAreaInsets()
  return (
    <View className="tr-screen" layout={{ paddingTop: insets.top }}>
      <ScrollView className="tr-scroll">
        <Training />
        <View className="tr-source">
          <SourceRow app="training" />
        </View>
      </ScrollView>
    </View>
  )
}

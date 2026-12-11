import React, { useState } from 'react';
import { ScrollView, Text, View } from 'react-native';
import { BlockIcon, type BlockIconName } from '../../../components/BlockIcon';
import { CssPressable } from '../../../components/CssPressable';
import { useAppTheme } from '../../../theme/ThemeProvider';
import { cap } from './gauge';
import './training.css';

const pc = (n: number): `${number}%` => `${n}%`;

const rings = [
  { id: 'effort', label: 'Effort', value: 0.72, detail: '72 of 100', r: 130 },
  { id: 'rest', label: 'Rest', value: 0.58, detail: '7 h 12 m', r: 104 },
  { id: 'move', label: 'Move', value: 0.86, detail: '8,640 steps', r: 78 },
] as const;

const week = [
  { day: 'M', effort: 54 },
  { day: 'T', effort: 81 },
  { day: 'W', effort: 38 },
  { day: 'T', effort: 66 },
  { day: 'F', effort: 92 },
  { day: 'S', effort: 45 },
  { day: 'S', effort: 72, today: true },
];

const zones = [
  { id: 'z1', label: 'Easy', minutes: 34 },
  { id: 'z2', label: 'Steady', minutes: 41 },
  { id: 'z3', label: 'Tempo', minutes: 22 },
  { id: 'z4', label: 'Hard', minutes: 11 },
  { id: 'z5', label: 'Max', minutes: 4 },
];

const stats: {
  icon: BlockIconName;
  label: string;
  value: string;
  unit: string;
  status: string;
  tone: 'good' | 'ok' | 'low';
}[] = [
  { icon: 'heart-pulse', label: 'Resting HR', value: '52', unit: 'bpm', status: 'Usual', tone: 'ok' },
  { icon: 'activity', label: 'HRV', value: '64', unit: 'ms', status: 'Above usual', tone: 'good' },
  { icon: 'moon', label: 'Sleep', value: '7:12', unit: 'h', status: 'Short', tone: 'low' },
  { icon: 'flame', label: 'Streak', value: '12', unit: 'days', status: 'Best this year', tone: 'good' },
];

const sessionColors = {
  effort: '#d95d2b',
  rest: '#2fa070',
  move: '#6f5cd6',
} as const;

const sessions: {
  icon: BlockIconName;
  name: string;
  detail: string;
  hue: 'effort' | 'rest' | 'move';
  bars: number[];
}[] = [
  { icon: 'bike', name: 'Evening ride', detail: 'Today · 48 min · 21.4 km', hue: 'effort', bars: [30, 55, 80, 65, 90, 45] },
  { icon: 'footprints', name: 'Lunch walk', detail: 'Today · 32 min · 2.9 km', hue: 'move', bars: [40, 45, 50, 42, 48, 44] },
  { icon: 'dumbbell', name: 'Strength', detail: 'Yesterday · 40 min', hue: 'effort', bars: [70, 20, 75, 25, 80, 30] },
  { icon: 'timer', name: 'Mobility', detail: 'Thu · 15 min', hue: 'rest', bars: [20, 25, 22, 28, 24, 20] },
];

export function TrainingScreen() {
  const { resolved } = useAppTheme();
  const [replayKey, setReplayKey] = useState(0);
  const zoneTotal = zones.reduce((n, z) => n + z.minutes, 0);
  const mutedColor = resolved === 'dark' ? '#9ca3af' : '#6b7280';

  return (
    <View className="tr-screen">
      <ScrollView
        className="tr-scroll"
        contentInsetAdjustmentBehavior="automatic"
        contentContainerStyle={{ paddingBottom: 96 }}
      >
        <View className="tr">
          <View className="tr-gauge-card">
            <View key={replayKey} className="tr-gauge">
              {rings.map((ring) => {
                const start = cap(ring.r, 0);
                const end = cap(ring.r, ring.value);
                const trackEnd = cap(ring.r, 1);
                return (
                  <View key={ring.id} className={`tr-ring tr-ring-${ring.id}`}>
                    <View className="tr-track" />
                    <View
                      className="tr-cap tr-cap-track"
                      style={{ left: trackEnd.left, top: trackEnd.top }}
                    />
                    <View className="tr-arc" />
                    <View
                      className="tr-cap tr-cap-start"
                      style={{ left: start.left, top: start.top }}
                    />
                    <View className="tr-cap tr-cap-end" style={{ left: end.left, top: end.top }} />
                  </View>
                );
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
            <CssPressable
              onPress={() => setReplayKey((k) => k + 1)}
              className="mt-3 rounded-full border border-app-border bg-app-surface-2 px-3.5 py-1.5 active:scale-95"
            >
              <Text className="text-xs font-semibold text-app-fg">Replay @starting-style rings</Text>
            </CssPressable>
          </View>

          <View className="tr-section">
            <Text className="tr-section-title">Effort this week</Text>
            <View className="tr-card">
              <View className="tr-bars">
                {week.map((d, i) => (
                  <View
                    key={String(i)}
                    className="tr-bar-col"
                    data-today={d.today === true ? '' : undefined}
                  >
                    <View className="tr-bar-slot">
                      <View className="tr-bar" style={{ height: pc(d.effort) }} />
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
                  <View
                    key={z.id}
                    className={`tr-zone tr-${z.id}`}
                    style={{ width: pc((z.minutes / zoneTotal) * 100) }}
                  />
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
                  <BlockIcon name={s.icon} size={16} color={mutedColor} />
                  <Text className="tr-stat-label">{s.label}</Text>
                </View>
                <Text className="tr-stat-value">
                  {s.value}
                  <Text className="tr-stat-unit">{` ${s.unit}`}</Text>
                </Text>
                <Text className="tr-stat-status" data-tone={s.tone}>
                  {s.status}
                </Text>
              </View>
            ))}
          </View>

          <View className="tr-section">
            <Text className="tr-section-title">Recent sessions</Text>
            <View className="tr-card tr-sessions">
              {sessions.map((s) => (
                <View key={s.name} className={`tr-session tr-hue-${s.hue}`}>
                  <View className="tr-session-icon">
                    <BlockIcon name={s.icon} size={20} color={sessionColors[s.hue]} />
                  </View>
                  <View className="tr-session-text">
                    <Text className="tr-session-name">{s.name}</Text>
                    <Text className="tr-session-detail">{s.detail}</Text>
                  </View>
                  <View className="tr-spark">
                    {s.bars.map((h, i) => (
                      <View key={String(i)} className="tr-spark-bar" style={{ height: pc(h) }} />
                    ))}
                  </View>
                </View>
              ))}
            </View>
          </View>
        </View>
      </ScrollView>
    </View>
  );
}

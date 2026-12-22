import React, { useState } from 'react';
import { ScrollView, Text, View } from 'react-native';
import { BlockIcon } from '../../../components/BlockIcon';
import { CssPressable } from '../../../components/CssPressable';
import { useAppTheme } from '../../../theme/ThemeProvider';
import { rings, sessionColors, sessions, stats, week, zones } from './data';
import { cap } from './gauge';
import './training.css';

const pc = (n: number): `${number}%` => `${n}%`;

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

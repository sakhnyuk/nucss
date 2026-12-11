import React, { useState } from 'react';
import { FlatList, Platform, ScrollView, Text, View } from 'react-native';
import { useHeaderHeight } from 'expo-router/react-navigation';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { BlockIcon } from '../../../components/BlockIcon';
import { CssPressable } from '../../../components/CssPressable';
import { days, details, hours, place, skyText, sun, type Hour, type Sky } from './data';
import './weather.css';

const skies: Sky[] = ['clear', 'cloudy', 'rain', 'dusk'];
const pc = (n: number): `${number}%` => `${n}%`;

const WHITE = '#fdfdfd';
const SOFT = 'rgba(255, 255, 255, 0.74)';

function HourCell({
  hour,
  active,
  onPress,
}: {
  hour: Hour;
  active: boolean;
  onPress: () => void;
}) {
  return (
    <CssPressable className="wx-hour" data-active={active ? '' : undefined} onPress={onPress}>
      <Text className="wx-hour-time">{hour.time}</Text>
      {hour.sky === 'clear' ? (
        <>
          <View className="wx-hour-icon wx-by-day items-center justify-center">
            <BlockIcon name="sun" size={20} color={WHITE} />
          </View>
          <View className="wx-hour-icon wx-by-night items-center justify-center">
            <BlockIcon name="moon" size={20} color={WHITE} />
          </View>
        </>
      ) : (
        <View className="wx-hour-icon items-center justify-center">
          <BlockIcon name={skyText[hour.sky].icon} size={20} color={WHITE} />
        </View>
      )}
      <Text className="wx-hour-rain">{hour.rain > 0 ? `${String(hour.rain)}%` : ' '}</Text>
      <Text className="wx-hour-temp">{`${String(hour.temp)}°`}</Text>
    </CssPressable>
  );
}

function Hours({ selected, onSelect }: { selected: number; onSelect: (i: number) => void }) {
  return (
    <FlatList
      horizontal
      showsHorizontalScrollIndicator={false}
      data={hours}
      keyExtractor={(_, i) => String(i)}
      style={{ height: 116 }}
      contentContainerStyle={{ paddingHorizontal: 4 }}
      renderItem={({ item, index }) => (
        <HourCell hour={item} active={index === selected} onPress={() => onSelect(index)} />
      )}
    />
  );
}

function SunPath() {
  const p = (sun.now - sun.rise) / (sun.set - sun.rise);
  const angle = Math.PI * (1 - p);
  const left = 128 + 129 * Math.cos(angle) - 9;
  const top = 128 - 129 * Math.sin(angle) - 9;
  const daylight = sun.set - sun.rise;

  return (
    <View className="wx-card wx-sun-card">
      <View className="wx-card-head">
        <BlockIcon name="sunrise" size={16} color={SOFT} />
        <Text className="wx-card-title">Sun</Text>
      </View>
      <View className="wx-arc-wrap">
        <View className="wx-arc">
          <View className="wx-sun-dot" style={{ left, top }} />
        </View>
        <View className="wx-horizon" />
      </View>
      <View className="wx-sun-row">
        <View>
          <Text className="wx-small">Sunrise</Text>
          <Text className="wx-sun-time">{sun.riseText}</Text>
        </View>
        <View className="wx-sun-mid">
          <Text className="wx-small">Daylight</Text>
          <Text className="wx-sun-time">{`${String(Math.floor(daylight))} h ${String(Math.round((daylight % 1) * 60))} m`}</Text>
        </View>
        <View className="wx-sun-end">
          <Text className="wx-small">Sunset</Text>
          <Text className="wx-sun-time">{sun.setText}</Text>
        </View>
      </View>
    </View>
  );
}

function TenDays() {
  const min = Math.min(...days.map((d) => d.low));
  const max = Math.max(...days.map((d) => d.high));
  const pct = (t: number) => ((t - min) / (max - min)) * 100;
  const now = hours[0]!.temp;

  return (
    <View className="wx-card">
      <View className="wx-card-head">
        <BlockIcon name="calendar" size={16} color={SOFT} />
        <Text className="wx-card-title">10-day forecast</Text>
      </View>
      {days.map((d, i) => {
        const l = pct(d.low);
        const w = pct(d.high) - l;
        return (
          <View key={`${d.name}-${String(i)}`} className="wx-day">
            <Text className="wx-day-name">{d.name}</Text>
            <View className="wx-day-icon">
              <BlockIcon name={d.icon} size={19} color={WHITE} />
              {d.rain === undefined ? null : <Text className="wx-day-rain">{pc(d.rain)}</Text>}
            </View>
            <Text className="wx-day-low">{`${String(d.low)}°`}</Text>
            <View className="wx-track">
              <View className="wx-range" style={{ left: pc(l), width: pc(w) }}>
                <View
                  className="wx-range-fill"
                  style={{ left: pc((-l / w) * 100), width: pc((100 / w) * 100) }}
                />
              </View>
              {i === 0 ? <View className="wx-now" style={{ left: pc(pct(now)) }} /> : null}
            </View>
            <Text className="wx-day-high">{`${String(d.high)}°`}</Text>
          </View>
        );
      })}
    </View>
  );
}

function Details() {
  return (
    <View className="wx-grid">
      <View className="wx-card wx-tile">
        <View className="wx-card-head">
          <BlockIcon name="sun" size={16} color={SOFT} />
          <Text className="wx-card-title">UV index</Text>
        </View>
        <Text className="wx-tile-value">{String(details.uv.value)}</Text>
        <Text className="wx-tile-label">{details.uv.label}</Text>
        <View className="wx-uv">
          <View className="wx-uv-mark" style={{ left: pc((details.uv.value / 11) * 100) }} />
        </View>
      </View>
      <View className="wx-card wx-tile">
        <View className="wx-card-head">
          <BlockIcon name="wind" size={16} color={SOFT} />
          <Text className="wx-card-title">Wind</Text>
        </View>
        <View className="wx-compass">
          <View className="wx-compass-ticks" />
          <Text className="wx-compass-n">N</Text>
          <View className="wx-compass-arrow">
            <BlockIcon name="navigation-2" size={20} color={WHITE} />
          </View>
          <View className="wx-compass-center">
            <Text className="wx-compass-speed">{String(details.wind.speed)}</Text>
            <Text className="wx-compass-unit">m/s</Text>
          </View>
        </View>
        <Text className="wx-tile-label">{`From ${details.wind.from}, gusts ${String(details.wind.gust)}`}</Text>
      </View>
      <View className="wx-card wx-tile">
        <View className="wx-card-head">
          <BlockIcon name="droplets" size={16} color={SOFT} />
          <Text className="wx-card-title">Humidity</Text>
        </View>
        <Text className="wx-tile-value">{pc(details.humidity.value)}</Text>
        <Text className="wx-tile-label">{`Dew point ${String(details.humidity.dew)}°`}</Text>
        <View className="wx-meter">
          <View className="wx-meter-fill" style={{ width: pc(details.humidity.value) }} />
        </View>
      </View>
      <View className="wx-card wx-tile">
        <View className="wx-card-head">
          <BlockIcon name="gauge" size={16} color={SOFT} />
          <Text className="wx-card-title">Pressure</Text>
        </View>
        <View className="wx-gauge">
          <View className="wx-gauge-ticks" />
          <View className="wx-gauge-needle" />
        </View>
        <Text className="wx-tile-value wx-tile-value-sm">{`${String(details.pressure.value)} hPa`}</Text>
        <Text className="wx-tile-label">{details.pressure.trend}</Text>
      </View>
    </View>
  );
}

export function WeatherScreen() {
  const [selected, setSelected] = useState(0);
  const headerHeight = useHeaderHeight();
  const insets = useSafeAreaInsets();
  const top = Platform.OS === 'ios' ? (headerHeight > 0 ? headerHeight : insets.top) : 0;
  const hour = hours[selected]!;

  return (
    <View className="wx-screen">
      <ScrollView className="wx-scroll" contentInsetAdjustmentBehavior="never">
        <View className="wx" data-sky={hour.sky}>
          <View className="wx-sky">
            {skies.map((s) => (
              <View
                key={s}
                className={`wx-sky-layer wx-sky-${s}`}
                data-on={s === hour.sky ? '' : undefined}
              />
            ))}
            <View className="wx-stars" />
            <View className="wx-scene" style={{ top }}>
              <View className="wx-sun" />
              <View className="wx-moon-glow" />
              <View className="wx-moon" />
              <View className="wx-clouds">
                <View className="wx-cloud wx-cloud-1" />
                <View className="wx-cloud wx-cloud-2" />
                <View className="wx-cloud wx-cloud-3" />
              </View>
            </View>
            <View className="wx-rain" />
          </View>
          <View className="wx-content" style={{ paddingTop: top + 20, paddingBottom: 112 }}>
            <View className="wx-hero">
              <Text className="wx-city">{place.city}</Text>
              <Text className="wx-region">{place.region}</Text>
              <Text className="wx-temp">{`${String(hour.temp)}°`}</Text>
              <Text className="wx-cond">
                {selected === 0
                  ? skyText[hour.sky].label
                  : `${skyText[hour.sky].label} at ${hour.time}:00`}
              </Text>
              <Text className="wx-hilo">{`H ${String(days[0]!.high)}°   L ${String(days[0]!.low)}°`}</Text>
            </View>
            <View className="wx-card wx-hours-card">
              <View className="wx-card-head wx-hours-head">
                <BlockIcon name="umbrella" size={16} color={SOFT} />
                <Text className="wx-card-text">
                  Showers from 18:00, clearing by 21:00. Tap an hour to see its sky.
                </Text>
              </View>
              <Hours selected={selected} onSelect={setSelected} />
            </View>
            <TenDays />
            <SunPath />
            <Details />
          </View>
        </View>
      </ScrollView>
    </View>
  );
}

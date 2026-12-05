// Today's weather, drawn in CSS (weather.css). The sky is the condition: four skies are stacked and the chosen one
// fades in (gradients don't interpolate, opacity does), with sun, moon, stars, clouds and rain as gradient layers;
// light mode is the day and dark mode the night. A press on an hour shows its sky. The ten-day bars are windows onto
// one gradient spanning the week's range, so a color is the same temperature on every row. Positions that come from
// data (the sun on its arc, the bars) are inline `layout` values; everything drawn is CSS.
import { Platform } from 'nitro-ui-core'
import type { StackNavigationOptions } from 'nitro-ui-navigation'
import { createListDataSource, List, useSafeAreaInsets } from 'nitro-ui-renderer'
import { ScrollView, Text, View } from '@nucss/core'
import { useMemo, useState, type ReactNode } from 'react'
import { Pressable } from '../../kit/pressable'
import { SourceRow } from '../app'
import { BlockIcon } from '../icons'
import { days, details, hours, place, skyText, sun, type Hour, type Sky } from './data'
import './weather.css'

const skies: Sky[] = ['clear', 'cloudy', 'rain', 'dusk']

/** A percentage for an inline `layout` value. */
const pc = (n: number): `${number}%` => `${n}%`

function HourCell({ hour, active, onPress }: { hour: Hour; active: boolean; onPress: () => void }) {
  return (
    <Pressable className="wx-hour" data-active={active ? '' : undefined} onPress={onPress}>
      <Text className="wx-hour-time">{hour.time}</Text>
      {hour.sky === 'clear' ? (
        // A clear hour is a sun by day and a moon by night: the dark scheme (`.dark` on the root) picks one.
        <>
          <BlockIcon name="sun" className="wx-hour-icon wx-by-day" />
          <BlockIcon name="moon" className="wx-hour-icon wx-by-night" />
        </>
      ) : (
        <BlockIcon name={skyText[hour.sky].icon} className="wx-hour-icon" />
      )}
      <Text className="wx-hour-rain">{hour.rain > 0 ? `${String(hour.rain)}%` : ' '}</Text>
      <Text className="wx-hour-temp">{`${String(hour.temp)}°`}</Text>
    </Pressable>
  )
}

type HourItem = { hour: { hour: Hour; active: boolean; onPress: () => void } }

function Hours({ selected, onSelect }: { selected: number; onSelect: (i: number) => void }) {
  const source = useMemo(() => createListDataSource<HourItem>(), [])
  source.replaceData(hours.map((hour, i) => ({ key: String(i), type: 'hour', data: { hour, active: i === selected, onPress: () => onSelect(i) } })))
  return (
    <List
      horizontal
      dataSource={source}
      estimatedItemSize={60}
      layout={{ flex: 0, height: 116 }}
      renderers={{ hour: ({ item }) => <HourCell {...item.data} /> }}
    />
  )
}

function SunPath() {
  // The arc is a half circle 260 wide; its dashed border's middle runs 129 from the center (128, 128) of its
  // padding box. The sun's angle goes from 180deg at sunrise to 0deg at sunset.
  const p = (sun.now - sun.rise) / (sun.set - sun.rise)
  const angle = Math.PI * (1 - p)
  const left = 128 + 129 * Math.cos(angle) - 9
  const top = 128 - 129 * Math.sin(angle) - 9
  const daylight = sun.set - sun.rise
  return (
    <View className="wx-card wx-sun-card">
      <View className="wx-card-head">
        <BlockIcon name="sunrise" className="size-4" />
        <Text className="wx-card-title">Sun</Text>
      </View>
      <View className="wx-arc-wrap">
        <View className="wx-arc">
          <View className="wx-sun-dot" layout={{ left, top }} />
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
  )
}

function TenDays() {
  const min = Math.min(...days.map((d) => d.low))
  const max = Math.max(...days.map((d) => d.high))
  const pct = (t: number) => ((t - min) / (max - min)) * 100
  const now = hours[0]!.temp
  return (
    <View className="wx-card">
      <View className="wx-card-head">
        <BlockIcon name="calendar" className="size-4" />
        <Text className="wx-card-title">10-day forecast</Text>
      </View>
      {days.map((d, i) => {
        const l = pct(d.low)
        const w = pct(d.high) - l
        return (
          <View key={`${d.name}-${String(i)}`} className="wx-day">
            <Text className="wx-day-name">{d.name}</Text>
            <View className="wx-day-icon">
              <BlockIcon name={d.icon} className="size-5" />
              {d.rain === undefined ? null : <Text className="wx-day-rain">{pc(d.rain)}</Text>}
            </View>
            <Text className="wx-day-low">{`${String(d.low)}°`}</Text>
            <View className="wx-track">
              {/* A window onto the week's gradient: the strip inside spans the whole track. */}
              <View className="wx-range" layout={{ left: pc(l), width: pc(w) }}>
                <View className="wx-range-fill" layout={{ left: pc((-l / w) * 100), width: pc((100 / w) * 100) }} />
              </View>
              {i === 0 ? <View className="wx-now" layout={{ left: pc(pct(now)) }} /> : null}
            </View>
            <Text className="wx-day-high">{`${String(d.high)}°`}</Text>
          </View>
        )
      })}
    </View>
  )
}

function Details() {
  return (
    <View className="wx-grid">
      <View className="wx-card wx-tile">
        <View className="wx-card-head">
          <BlockIcon name="sun" className="size-4" />
          <Text className="wx-card-title">UV index</Text>
        </View>
        <Text className="wx-tile-value">{String(details.uv.value)}</Text>
        <Text className="wx-tile-label">{details.uv.label}</Text>
        <View className="wx-uv">
          <View className="wx-uv-mark" layout={{ left: pc((details.uv.value / 11) * 100) }} />
        </View>
      </View>
      <View className="wx-card wx-tile">
        <View className="wx-card-head">
          <BlockIcon name="wind" className="size-4" />
          <Text className="wx-card-title">Wind</Text>
        </View>
        <View className="wx-compass">
          <View className="wx-compass-ticks" />
          <Text className="wx-compass-n">N</Text>
          <View className="wx-compass-arrow">
            <BlockIcon name="navigation-2" className="size-6" />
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
          <BlockIcon name="droplets" className="size-4" />
          <Text className="wx-card-title">Humidity</Text>
        </View>
        <Text className="wx-tile-value">{pc(details.humidity.value)}</Text>
        <Text className="wx-tile-label">{`Dew point ${String(details.humidity.dew)}°`}</Text>
        <View className="wx-meter">
          <View className="wx-meter-fill" layout={{ width: pc(details.humidity.value) }} />
        </View>
      </View>
      <View className="wx-card wx-tile">
        <View className="wx-card-head">
          <BlockIcon name="gauge" className="size-4" />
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
  )
}

/**
 * The weather; `footer` goes at the end, on the sky (the app's Source row). `top` is the space the content leaves
 * at the top for what covers it (the navigation bar): the sky itself starts at the very top.
 */
export function Weather({ footer, top = 0 }: { footer?: ReactNode; top?: number }) {
  const [selected, setSelected] = useState(0)
  const hour = hours[selected]!
  return (
    <View className="wx" data-sky={hour.sky}>
      <View className="wx-sky">
        {skies.map((s) => (
          <View key={s} className={`wx-sky-layer wx-sky-${s}`} data-on={s === hour.sky ? '' : undefined} />
        ))}
        <View className="wx-stars" />
        {/* What hangs in the sky is placed below the bar, as the content is. */}
        <View className="wx-scene" layout={{ top }}>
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
      <View className="wx-content" layout={{ paddingTop: top + 28 }}>
        <View className="wx-hero">
          <Text className="wx-city">{place.city}</Text>
          <Text className="wx-region">{place.region}</Text>
          <Text className="wx-temp">{`${String(hour.temp)}°`}</Text>
          <Text className="wx-cond">{selected === 0 ? skyText[hour.sky].label : `${skyText[hour.sky].label} at ${hour.time}:00`}</Text>
          <Text className="wx-hilo">{`H ${String(days[0]!.high)}°   L ${String(days[0]!.low)}°`}</Text>
        </View>
        <View className="wx-card wx-hours-card">
          <View className="wx-card-head wx-hours-head">
            <BlockIcon name="umbrella" className="size-4" />
            <Text className="wx-card-text">Showers from 18:00, clearing by 21:00. Tap an hour to see its sky.</Text>
          </View>
          <Hours selected={selected} onSelect={setSelected} />
        </View>
        <TenDays />
        <SunPath />
        <Details />
        {footer}
      </View>
    </View>
  )
}

/**
 * The app's screen: the sky from the top edge of the screen, under the navigation bar (see-through on iOS), the
 * content below the bar; the content scrolls under the bar. The scroll view adds no inset of its own
 * (`contentInsetAdjustmentBehavior="never"`): the content's top padding is the bar's height.
 */
export function WeatherApp() {
  const insets = useSafeAreaInsets()
  return (
    <View className="wx-screen">
      <ScrollView className="wx-scroll" contentInsetAdjustmentBehavior="never">
        <Weather top={insets.top} footer={<View className="wx-source"><SourceRow app="weather" /></View>} />
      </ScrollView>
    </View>
  )
}

/**
 * The screen's stack options: on iOS the bar is see-through over the sky, so its title is white; Android's bar is the
 * platform's own surface, where its default title color reads.
 */
export const weatherOptions: StackNavigationOptions = Platform.OS === 'ios' ? { headerTintColor: 'white' } : {}

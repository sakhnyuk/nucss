// Generated weather for one day in a coastal city: hours, ten days, details. Temperatures in °C.
import type { BlockIconName } from '../icons'

export type Sky = 'clear' | 'cloudy' | 'rain' | 'dusk'

export interface Hour {
  time: string
  temp: number
  sky: Sky
  /** Chance of rain, %. */
  rain: number
}

export const place = { city: 'Bergen', region: 'Vestland, Norway' }

export const hours: Hour[] = [
  { time: 'Now', temp: 14, sky: 'clear', rain: 0 },
  { time: '15', temp: 15, sky: 'clear', rain: 0 },
  { time: '16', temp: 15, sky: 'cloudy', rain: 10 },
  { time: '17', temp: 13, sky: 'cloudy', rain: 30 },
  { time: '18', temp: 12, sky: 'rain', rain: 70 },
  { time: '19', temp: 11, sky: 'rain', rain: 80 },
  { time: '20', temp: 11, sky: 'cloudy', rain: 40 },
  { time: '21', temp: 10, sky: 'dusk', rain: 10 },
  { time: '22', temp: 9, sky: 'dusk', rain: 0 },
  { time: '23', temp: 9, sky: 'clear', rain: 0 },
  { time: '00', temp: 8, sky: 'clear', rain: 0 },
  { time: '01', temp: 8, sky: 'cloudy', rain: 0 },
]

export const skyText: Record<Sky, { label: string; icon: BlockIconName }> = {
  clear: { label: 'Clear', icon: 'sun' },
  cloudy: { label: 'Cloudy', icon: 'cloud' },
  rain: { label: 'Rain showers', icon: 'cloud-rain' },
  dusk: { label: 'Clear evening', icon: 'sunset' },
}

export interface Day {
  name: string
  icon: BlockIconName
  low: number
  high: number
  rain?: number
}

export const days: Day[] = [
  { name: 'Today', icon: 'cloud-sun', low: 8, high: 15, rain: 70 },
  { name: 'Fri', icon: 'cloud-rain', low: 7, high: 11, rain: 90 },
  { name: 'Sat', icon: 'cloud-rain', low: 6, high: 10, rain: 60 },
  { name: 'Sun', icon: 'cloud', low: 7, high: 13 },
  { name: 'Mon', icon: 'cloud-sun', low: 9, high: 17 },
  { name: 'Tue', icon: 'sun', low: 11, high: 21 },
  { name: 'Wed', icon: 'sun', low: 12, high: 23 },
  { name: 'Thu', icon: 'cloud-sun', low: 10, high: 19 },
  { name: 'Fri', icon: 'cloud', low: 9, high: 16, rain: 30 },
  { name: 'Sat', icon: 'cloud-rain', low: 8, high: 14, rain: 60 },
]

/** Today's sun, as hours of the day. */
export const sun = { rise: 5.2, set: 22.05, now: 14.33, riseText: '05:12', setText: '22:03' }

export const details = {
  uv: { value: 5, label: 'Moderate' },
  wind: { speed: 6, gust: 11, from: 'SW', degrees: 225 },
  humidity: { value: 72, dew: 9 },
  pressure: { value: 1012, trend: 'Falling slowly' },
}

import type { BlockIconName } from '../../../components/BlockIcon';

export interface Leg {
  id: string;
  flight: string;
  from: { code: string; city: string };
  to: { code: string; city: string; country: string };
  day: string;
  date: string;
  departs: string;
  arrives: string;
  duration: string;
  gate: string;
  gateNote?: string;
  boards: string;
  seat: string;
  group: string;
  ref: string;
  band: 'photo' | 'sea' | 'night';
  notes: { icon: BlockIconName; title: string; detail: string }[];
}

export const passenger = 'Inês Almeida';

export const legs: Leg[] = [
  {
    id: 'out',
    flight: '2048',
    from: { code: 'OSL', city: 'Oslo' },
    to: { code: 'LIS', city: 'Lisbon', country: 'Portugal' },
    day: '14 May',
    date: 'Thu 14 May',
    departs: '07:40',
    arrives: '10:45',
    duration: '4h 05m',
    gate: 'D7',
    gateNote: 'Was D12',
    boards: '07:05',
    seat: '14A',
    group: '2',
    ref: 'ZK7Q9P',
    band: 'photo',
    notes: [
      { icon: 'luggage', title: 'Bag drop closes 06:55', detail: 'One checked bag, 23 kg' },
      { icon: 'shield-check', title: 'Fast track security', detail: 'Lane 3, east hall' },
      { icon: 'armchair', title: 'Seat 14A', detail: 'Window, left side' },
    ],
  },
  {
    id: 'island',
    flight: '0417',
    from: { code: 'LIS', city: 'Lisbon' },
    to: { code: 'FNC', city: 'Funchal', country: 'Madeira' },
    day: '17 May',
    date: 'Sun 17 May',
    departs: '09:15',
    arrives: '11:00',
    duration: '1h 45m',
    gate: '12',
    boards: '08:40',
    seat: '3C',
    group: '1',
    ref: 'ZK7Q9P',
    band: 'sea',
    notes: [
      { icon: 'luggage', title: 'Cabin bag only', detail: 'Up to 10 kg' },
      { icon: 'clock', title: 'Gate closes 08:55', detail: 'Twenty minutes before departure' },
      { icon: 'armchair', title: 'Seat 3C', detail: 'Aisle, extra legroom' },
    ],
  },
  {
    id: 'home',
    flight: '3306',
    from: { code: 'FNC', city: 'Funchal' },
    to: { code: 'OSL', city: 'Oslo', country: 'Norway' },
    day: '21 May',
    date: 'Thu 21 May',
    departs: '13:30',
    arrives: '19:10',
    duration: '4h 40m',
    gate: '5',
    boards: '12:55',
    seat: '21F',
    group: '3',
    ref: 'R4MW2T',
    band: 'night',
    notes: [
      { icon: 'luggage', title: 'Bag drop closes 12:45', detail: 'One checked bag, 23 kg' },
      { icon: 'map-pin', title: 'Terminal 1', detail: 'Departures, upper floor' },
      { icon: 'armchair', title: 'Seat 21F', detail: 'Window, right side' },
    ],
  },
];

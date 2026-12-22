import React from 'react';
import {
  Activity,
  Armchair,
  ArrowDownLeft,
  ArrowUpRight,
  Bike,
  BookOpen,
  Calendar,
  Car,
  CheckCheck,
  ChevronLeft,
  ChevronRight,
  Clock,
  Cloud,
  CloudRain,
  CloudSun,
  Coffee,
  Droplets,
  Dumbbell,
  Ellipsis,
  Flame,
  Footprints,
  Gauge,
  HeartPulse,
  Luggage,
  MapPin,
  Mic,
  Moon,
  Navigation2,
  Nfc,
  Plane,
  Plus,
  Radio,
  Search,
  SendHorizontal,
  ShieldCheck,
  ShoppingBag,
  Smile,
  Sun,
  Sunrise,
  Sunset,
  Timer,
  TrainFront,
  TrendingUp,
  Umbrella,
  Utensils,
  Wind,
  type LucideIcon,
} from 'lucide-react-native';

export type BlockIconName =
  | 'activity'
  | 'armchair'
  | 'arrow-down-left'
  | 'arrow-up-right'
  | 'bike'
  | 'book-open'
  | 'calendar'
  | 'car'
  | 'check-check'
  | 'chevron-left'
  | 'chevron-right'
  | 'clock'
  | 'cloud'
  | 'cloud-rain'
  | 'cloud-sun'
  | 'coffee'
  | 'droplets'
  | 'dumbbell'
  | 'ellipsis'
  | 'flame'
  | 'footprints'
  | 'gauge'
  | 'heart-pulse'
  | 'luggage'
  | 'map-pin'
  | 'mic'
  | 'moon'
  | 'navigation-2'
  | 'nfc'
  | 'plane'
  | 'plus'
  | 'radio'
  | 'search'
  | 'send-horizontal'
  | 'shield-check'
  | 'shopping-bag'
  | 'smile'
  | 'sun'
  | 'sunrise'
  | 'sunset'
  | 'timer'
  | 'train-front'
  | 'trending-up'
  | 'umbrella'
  | 'utensils'
  | 'wind';

const ICONS: Record<BlockIconName, LucideIcon> = {
  activity: Activity,
  armchair: Armchair,
  'arrow-down-left': ArrowDownLeft,
  'arrow-up-right': ArrowUpRight,
  bike: Bike,
  'book-open': BookOpen,
  calendar: Calendar,
  car: Car,
  'check-check': CheckCheck,
  'chevron-left': ChevronLeft,
  'chevron-right': ChevronRight,
  clock: Clock,
  cloud: Cloud,
  'cloud-rain': CloudRain,
  'cloud-sun': CloudSun,
  coffee: Coffee,
  droplets: Droplets,
  dumbbell: Dumbbell,
  ellipsis: Ellipsis,
  flame: Flame,
  footprints: Footprints,
  gauge: Gauge,
  'heart-pulse': HeartPulse,
  luggage: Luggage,
  'map-pin': MapPin,
  mic: Mic,
  moon: Moon,
  'navigation-2': Navigation2,
  nfc: Nfc,
  plane: Plane,
  plus: Plus,
  radio: Radio,
  search: Search,
  'send-horizontal': SendHorizontal,
  'shield-check': ShieldCheck,
  'shopping-bag': ShoppingBag,
  smile: Smile,
  sun: Sun,
  sunrise: Sunrise,
  sunset: Sunset,
  timer: Timer,
  'train-front': TrainFront,
  'trending-up': TrendingUp,
  umbrella: Umbrella,
  utensils: Utensils,
  wind: Wind,
};

export interface BlockIconProps {
  name: BlockIconName;
  size?: number;
  color?: string;
  strokeWidth?: number;
}

export function BlockIcon({ name, size = 18, color = '#64748b', strokeWidth = 2 }: BlockIconProps) {
  const Icon = ICONS[name];
  return <Icon size={size} color={color} strokeWidth={strokeWidth} />;
}

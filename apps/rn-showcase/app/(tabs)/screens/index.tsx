import React from 'react';
import { ScrollView, Text, View } from 'react-native';
import { useRouter } from 'expo-router';
import { BlockIcon, type BlockIconName } from '../../../src/components/BlockIcon';
import { CssPressable } from '../../../src/components/CssPressable';
import { useAppTheme } from '../../../src/theme/ThemeProvider';

interface ScreenCardItem {
  id: string;
  route:
    | '/(tabs)/screens/radio'
    | '/(tabs)/screens/boarding-pass'
    | '/(tabs)/screens/weather'
    | '/(tabs)/screens/chat'
    | '/(tabs)/screens/wallet'
    | '/(tabs)/screens/day'
    | '/(tabs)/screens/training';
  title: string;
  summary: string;
  tags: string[];
  icon: BlockIconName;
  swatchClass: string;
}

const SCREENS: ScreenCardItem[] = [
  {
    id: 'radio',
    route: '/(tabs)/screens/radio',
    title: 'FM radio',
    summary: 'Switch stations to recolor the vinyl label and case. Visual demo only.',
    tags: [':has()', '@font-face', 'Tailwind Grid'],
    icon: 'radio',
    swatchClass: 'bg-linear-to-br from-orange-500 to-rose-600',
  },
  {
    id: 'boarding-pass',
    route: '/(tabs)/screens/boarding-pass',
    title: 'Boarding pass',
    summary: 'Radial mask notches, repeating-gradient barcode, named grid areas, 3-card stack.',
    tags: ['mask-composite', 'grid-areas', '@keyframes'],
    icon: 'plane',
    swatchClass: 'bg-linear-to-br from-amber-500 to-orange-600',
  },
  {
    id: 'weather',
    route: '/(tabs)/screens/weather',
    title: 'Weather',
    summary: 'Crossfading oklch skies, day/night switch, animated clouds & rain, 10-day range bars.',
    tags: ['in oklch', 'light-dark()', 'conic ticks'],
    icon: 'cloud-sun',
    swatchClass: 'bg-linear-to-br from-sky-500 to-indigo-600',
  },
  {
    id: 'chat',
    route: '/(tabs)/screens/chat',
    title: 'Chat',
    summary: 'Grouped bubble corners via :first-child/:last-child, :has() reactions, poll, @starting-style.',
    tags: [':has()', '@starting-style', 'typing dots'],
    icon: 'send-horizontal',
    swatchClass: 'bg-linear-to-br from-violet-500 to-fuchsia-600',
  },
  {
    id: 'wallet',
    route: '/(tabs)/screens/wallet',
    title: 'Wallet',
    summary: 'Pure-CSS titanium, weave, aurora & guilloche card materials, calc() overlap, 3D tilt.',
    tags: ['conic/radial', 'blend-mode', '3D :active'],
    icon: 'nfc',
    swatchClass: 'bg-linear-to-br from-slate-700 to-indigo-900',
  },
  {
    id: 'day',
    route: '/(tabs)/screens/day',
    title: 'Day',
    summary: 'Time-placed events, overlapping columns, @container narrow/short rules, color-mix() tints.',
    tags: ['@container', 'color-mix()', 'hatching'],
    icon: 'calendar',
    swatchClass: 'bg-linear-to-br from-rose-500 to-amber-500',
  },
  {
    id: 'training',
    route: '/(tabs)/screens/training',
    title: 'Training',
    summary: 'Conic arcs masked into rings with round caps, @starting-style sweep, zones & stats grid.',
    tags: ['conic + mask', '@starting-style', 'grid'],
    icon: 'flame',
    swatchClass: 'bg-linear-to-br from-emerald-500 to-teal-600',
  },
];

export default function ScreensIndex() {
  const router = useRouter();
  const { resolved } = useAppTheme();
  const chevronColor = resolved === 'dark' ? '#94a3b8' : '#64748b';

  return (
    <ScrollView
      className="flex-1 bg-app-bg"
      contentContainerClassName="flex flex-col gap-4 px-4 pt-3 pb-28"
      contentInsetAdjustmentBehavior="automatic"
    >
      <Text className="text-[14px] leading-[20px] text-app-muted">
        Seven full screens drawn in CSS on stock React Native Fabric with @nucss/rn: Taffy Grid,
        @container queries, native CssPaint gradients/masks, and CssMotion.
      </Text>

      <View className="grid grid-cols-1 gap-3 md:grid-cols-2">
        {SCREENS.map((item) => (
          <CssPressable
            key={item.id}
            onPress={() => router.push(item.route)}
            className="flex flex-row items-center gap-3.5 rounded-2xl border border-app-border bg-app-surface p-3.5 shadow-sm active:scale-[0.98]"
          >
            <View
              className={`flex size-12 shrink-0 items-center justify-center rounded-xl ${item.swatchClass}`}
            >
              <BlockIcon name={item.icon} size={22} color="#ffffff" />
            </View>
            <View className="flex flex-1 flex-col gap-1">
              <Text className="text-[16px] font-bold text-app-fg">{item.title}</Text>
              <Text className="text-[13px] leading-[18px] text-app-muted">{item.summary}</Text>
              <View className="mt-1 flex flex-row flex-wrap gap-1.5">
                {item.tags.map((tag) => (
                  <View key={tag} className="rounded-md bg-app-surface-2 px-2 py-0.5">
                    <Text className="text-[11px] font-semibold text-app-muted">{tag}</Text>
                  </View>
                ))}
              </View>
            </View>
            <BlockIcon name="chevron-right" size={18} color={chevronColor} />
          </CssPressable>
        ))}
      </View>
    </ScrollView>
  );
}

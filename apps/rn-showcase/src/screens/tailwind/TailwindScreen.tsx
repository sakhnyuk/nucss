import React, { useState } from 'react';
import { ScrollView, Text, TextInput, View } from 'react-native';
import type { ColorSchemePreference } from '@nucss/rn';
import { Sparkles } from 'lucide-react-native';
import { CssPressable } from '../../components/CssPressable';
import { DemoCard, DocSection, PillButton } from '../../components/DocPrimitives';
import { useAppTheme } from '../../theme/ThemeProvider';

type ContainerWidth = 'narrow' | 'medium' | 'full';

const ACCENT_PRESETS = [
  { label: 'Indigo', value: 'oklch(0.58 0.22 268)' },
  { label: 'Emerald', value: 'oklch(0.62 0.17 160)' },
  { label: 'Coral', value: 'oklch(0.65 0.21 28)' },
  { label: 'Amber', value: 'oklch(0.72 0.17 75)' },
] as const;

export function TailwindScreen() {
  const { preference, resolved, setPreference } = useAppTheme();
  const [cqWidth, setCqWidth] = useState<ContainerWidth>('full');
  const [tileCount, setTileCount] = useState(5);
  const [reverseOrder, setReverseOrder] = useState(false);
  const [showBadge, setShowBadge] = useState(true);
  const [accentIdx, setAccentIdx] = useState(0);
  const [note, setNote] = useState('');

  const accent = ACCENT_PRESETS[accentIdx]!;
  const containerWidthClass =
    cqWidth === 'narrow' ? 'w-[180px]' : cqWidth === 'medium' ? 'w-[270px]' : 'w-full';
  const mutedColor = resolved === 'dark' ? '#94a3b8' : '#64748b';

  return (
    <ScrollView
      className="flex-1 bg-app-bg"
      contentContainerClassName="flex flex-col gap-5 px-4 pt-3 pb-28"
      contentInsetAdjustmentBehavior="automatic"
    >
      {/* Header + 3-way Theme Segmented Control */}
      <DemoCard className="bg-linear-to-br from-indigo-500/12 via-app-surface to-fuchsia-500/12">
        <View className="flex flex-row items-center gap-2.5">
          <View className="flex size-9 items-center justify-center rounded-xl bg-app-accent">
            <Sparkles size={18} color="#ffffff" />
          </View>
          <View className="flex flex-1 flex-col">
            <Text className="text-[16px] font-bold text-app-fg">@nucss/tailwind + @nucss/rn</Text>
            <Text className="text-[12px] text-app-muted">
              Compiled at build time via Metro into TargetProfile::RnFull
            </Text>
          </View>
        </View>
        <View className="flex flex-row gap-1.5 rounded-xl bg-app-surface-2 p-1">
          {(['system', 'light', 'dark'] as ColorSchemePreference[]).map((mode) => {
            const active = preference === mode;
            return (
              <CssPressable
                key={mode}
                onPress={() => setPreference(mode)}
                className={
                  active
                    ? 'flex flex-1 items-center justify-center rounded-lg bg-app-surface py-1.5 shadow-sm'
                    : 'flex flex-1 items-center justify-center rounded-lg py-1.5'
                }
              >
                <Text
                  className={
                    active
                      ? 'text-xs font-bold text-app-fg capitalize'
                      : 'text-xs font-medium text-app-muted capitalize'
                  }
                >
                  {mode === 'system' ? `System (${resolved})` : mode}
                </Text>
              </CssPressable>
            );
          })}
        </View>
      </DemoCard>

      {/* 1. Responsive @container card */}
      <DocSection
        title="Container Queries (@container)"
        description="Resize the wrapper below: @container/card switches layout from vertical to horizontal at @[230px] and adds a badge at @[300px]."
      >
        <DemoCard>
          <View className="flex flex-row gap-2">
            <PillButton
              label="180px"
              active={cqWidth === 'narrow'}
              onPress={() => setCqWidth('narrow')}
            />
            <PillButton
              label="270px"
              active={cqWidth === 'medium'}
              onPress={() => setCqWidth('medium')}
            />
            <PillButton
              label="100%"
              active={cqWidth === 'full'}
              onPress={() => setCqWidth('full')}
            />
          </View>
          <View
            className={`@container/card ${containerWidthClass} rounded-xl border border-dashed border-app-border bg-app-bg p-2.5`}
          >
            <View className="flex flex-col gap-2.5 rounded-xl border border-app-border bg-app-surface p-3 @[230px]/card:flex-row @[230px]/card:items-center @[300px]/card:border-app-accent">
              <View className="flex size-12 shrink-0 items-center justify-center rounded-xl bg-linear-to-br from-sky-500 to-indigo-600">
                <Text className="text-xs font-bold text-white">@cq</Text>
              </View>
              <View className="flex flex-col gap-0.5 @[230px]/card:flex-1">
                <Text className="text-sm font-bold text-app-fg">Adaptive Card</Text>
                <Text className="text-xs text-app-muted">
                  Responds to container width, not screen width.
                </Text>
              </View>
              <View className="hidden rounded-full bg-emerald-500/15 px-2.5 py-1 @[300px]/card:flex">
                <Text className="text-[11px] font-bold text-emerald-600 dark:text-emerald-400">
                  Wide
                </Text>
              </View>
            </View>
          </View>
        </DemoCard>
      </DocSection>

      {/* 2. CSS Grid */}
      <DocSection
        title="CSS Grid (grid-cols-*, col-span-*, auto-fill)"
        description="Real CSS Grid tracks via Rust Taffy: bento spans plus dynamic auto-fill columns."
      >
        <DemoCard>
          <View className="grid grid-cols-3 gap-2">
            <View className="col-span-2 row-span-2 flex flex-col justify-between rounded-xl bg-linear-to-br from-violet-600 to-indigo-600 p-3">
              <Text className="text-[11px] font-bold tracking-wider text-white/80 uppercase">
                col-span-2 · row-span-2
              </Text>
              <Text className="text-lg font-bold text-white">Bento Hero</Text>
            </View>
            <View className="flex h-14 items-center justify-center rounded-xl bg-sky-500/15 border border-sky-500/30">
              <Text className="text-xs font-bold text-sky-600 dark:text-sky-300">1×1</Text>
            </View>
            <View className="flex h-14 items-center justify-center rounded-xl bg-pink-500/15 border border-pink-500/30">
              <Text className="text-xs font-bold text-pink-600 dark:text-pink-300">1×1</Text>
            </View>
            <View className="col-span-3 flex flex-row items-center justify-between rounded-xl bg-app-surface-2 px-3 py-2">
              <Text className="text-xs font-semibold text-app-fg">col-span-3 footer track</Text>
              <Text className="text-[11px] font-mono text-app-muted">gap-2</Text>
            </View>
          </View>

          <View className="flex flex-row flex-wrap gap-2">
            <PillButton label="+ Tile" onPress={() => setTileCount((n) => Math.min(9, n + 1))} />
            <PillButton label="− Tile" onPress={() => setTileCount((n) => Math.max(2, n - 1))} />
            <PillButton
              label={reverseOrder ? 'order: swapped' : 'Swap order'}
              active={reverseOrder}
              onPress={() => setReverseOrder((v) => !v)}
            />
          </View>

          <View className="grid grid-cols-[repeat(auto-fill,minmax(84px,1fr))] gap-2">
            {Array.from({ length: tileCount }, (_, i) => {
              const isFirst = i === 0;
              const isLast = i === tileCount - 1;
              const orderCls =
                reverseOrder && isFirst
                  ? 'order-last bg-amber-500'
                  : reverseOrder && isLast
                    ? 'order-first bg-emerald-500'
                    : 'bg-app-accent-soft';
              const textCls =
                reverseOrder && (isFirst || isLast)
                  ? 'text-xs font-bold text-white'
                  : 'text-xs font-bold text-app-accent';
              return (
                <View
                  key={i}
                  className={`flex h-11 items-center justify-center rounded-xl ${orderCls}`}
                >
                  <Text className={textCls}>{`#${i + 1}`}</Text>
                </View>
              );
            })}
          </View>
        </DemoCard>
      </DocSection>

      {/* 3. Gradients, inset + multi shadows, outlines */}
      <DocSection
        title="Gradients, Inset Shadows & Outlines"
        description="Native CssPaint renders multi-stop gradients, inset shadows, rings, and dashed outlines with offset."
      >
        <DemoCard>
          <View className="grid grid-cols-2 gap-2.5">
            <View className="flex h-20 flex-col justify-end rounded-2xl bg-linear-to-br from-cyan-500 via-blue-600 to-purple-600 p-2.5">
              <Text className="text-xs font-bold text-white">bg-linear-to-br</Text>
            </View>
            <View className="flex h-20 flex-col justify-end rounded-2xl bg-linear-to-r from-amber-400 via-orange-500 to-rose-600 p-2.5">
              <Text className="text-xs font-bold text-white">from · via · to</Text>
            </View>
            <View className="flex h-20 items-center justify-center rounded-2xl bg-app-surface-2 inset-shadow-sm shadow-md p-2.5">
              <Text className="text-xs font-semibold text-app-fg text-center">
                inset-shadow-sm + shadow-md
              </Text>
            </View>
            <View className="flex h-20 items-center justify-center rounded-2xl border-2 border-app-accent bg-app-accent-soft outline-2 outline-dashed outline-violet-500 outline-offset-3 p-2">
              <Text className="text-xs font-semibold text-app-accent text-center">
                outline-dashed + offset-3
              </Text>
            </View>
          </View>
        </DemoCard>
      </DocSection>

      {/* 4. Variants: dark:, ios:, android:, platform color roles, local islands */}
      <DocSection
        title="Variants (dark:, ios:, android:) & Platform Roles"
        description="One stylesheet adapts to platform, color scheme, and local .light / .dark islands with zero React contexts."
      >
        <DemoCard>
          <View className="flex flex-row items-center justify-between rounded-xl border p-3 ios:border-blue-500/40 ios:bg-blue-500/10 android:border-emerald-500/40 android:bg-emerald-500/10">
            <Text className="text-xs font-bold ios:text-blue-600 dark:ios:text-blue-300 android:text-emerald-700 dark:android:text-emerald-300">
              Platform variant active
            </Text>
            <Text className="text-xs font-mono text-app-muted ios:flex hidden">ios:*</Text>
            <Text className="text-xs font-mono text-app-muted android:flex hidden">android:*</Text>
          </View>

          <View className="grid grid-cols-4 gap-2">
            <View className="flex h-11 items-center justify-center rounded-xl bg-system-blue">
              <Text className="text-[11px] font-bold text-white">blue</Text>
            </View>
            <View className="flex h-11 items-center justify-center rounded-xl bg-system-green">
              <Text className="text-[11px] font-bold text-white">green</Text>
            </View>
            <View className="flex h-11 items-center justify-center rounded-xl bg-system-orange">
              <Text className="text-[11px] font-bold text-white">orange</Text>
            </View>
            <View className="flex h-11 items-center justify-center rounded-xl bg-system-pink">
              <Text className="text-[11px] font-bold text-white">pink</Text>
            </View>
          </View>

          <View className="grid grid-cols-2 gap-2">
            <View className="light rounded-xl border border-app-border bg-app-bg p-3">
              <Text className="text-xs font-bold text-app-fg">.light island</Text>
              <Text className="text-[11px] text-app-muted">Always light tokens</Text>
            </View>
            <View className="dark rounded-xl border border-app-border bg-app-bg p-3">
              <Text className="text-xs font-bold text-app-fg">.dark island</Text>
              <Text className="text-[11px] text-app-muted">Always dark tokens</Text>
            </View>
          </View>
        </DemoCard>
      </DocSection>

      {/* 5. Interactive selectors: :active, :focus-within, :has(), group-active */}
      <DocSection
        title="Selectors (:active, :focus-within, :has())"
        description="Press the card, focus the input, or toggle the badge to drive pure CSS state rules."
      >
        <DemoCard>
          <CssPressable className="group flex flex-row items-center justify-between rounded-xl border border-app-border bg-app-surface-2 p-3 transition-transform duration-150 active:scale-[0.97] active:border-app-accent">
            <View className="flex flex-col">
              <Text className="text-sm font-bold text-app-fg group-active:text-app-accent">
                Press and hold me
              </Text>
              <Text className="text-xs text-app-muted">active:scale-[0.97] + group-active:</Text>
            </View>
            <View className="size-8 rounded-full bg-app-accent-soft transition-transform duration-150 group-active:scale-110 group-active:bg-app-accent" />
          </CssPressable>

          <View className="flex flex-row items-center rounded-xl border border-app-border bg-app-bg px-3 py-1 focus-within:border-app-accent focus-within:ring-2 focus-within:ring-app-accent/30">
            <TextInput
              className="h-9 flex-1 text-sm text-app-fg"
              placeholder="Tap to trigger focus-within:ring-2"
              placeholderTextColor={mutedColor}
              value={note}
              onChangeText={setNote}
            />
          </View>

          <View className="flex flex-col gap-2">
            <View className="flex flex-row items-center justify-between">
              <Text className="text-xs text-app-muted">Parent matches has-[.tw-badge]:</Text>
              <PillButton
                label={showBadge ? 'Remove badge' : 'Add badge'}
                active={showBadge}
                onPress={() => setShowBadge((v) => !v)}
              />
            </View>
            <View className="flex flex-row items-center justify-between rounded-xl border border-app-border bg-app-bg p-3 has-[.tw-badge]:border-emerald-500 has-[.tw-badge]:ring-2 has-[.tw-badge]:ring-emerald-500/25">
              <Text className="text-xs font-semibold text-app-fg">
                Card styled by :has(.tw-badge)
              </Text>
              {showBadge ? (
                <View className="tw-badge rounded-full bg-emerald-500 px-2.5 py-0.5">
                  <Text className="text-[11px] font-bold text-white">LIVE</Text>
                </View>
              ) : null}
            </View>
          </View>
        </DemoCard>
      </DocSection>

      {/* 6. Arbitrary values, calc(), oklch(), color-mix(), inline CSS vars */}
      <DocSection
        title="Arbitrary Values, calc(), oklch & CSS Variables"
        description="Mixed percentage + length calc() and runtime inline custom properties flowing into color-mix()."
      >
        <DemoCard>
          <View className="flex flex-row flex-wrap gap-2">
            {ACCENT_PRESETS.map((p, i) => (
              <PillButton
                key={p.label}
                label={p.label}
                active={i === accentIdx}
                onPress={() => setAccentIdx(i)}
              />
            ))}
          </View>

          <View
            className="flex flex-col gap-2 rounded-xl border border-app-border bg-app-bg p-3"
            style={{ '--demo-accent': accent.value }}
          >
            <View className="w-[calc(100%-32px)] rounded-lg bg-[var(--demo-accent)] px-3 py-2">
              <Text className="text-xs font-bold text-white">
                w-[calc(100%-32px)] · var(--demo-accent)
              </Text>
            </View>
            <View className="rounded-lg border border-[var(--demo-accent)] bg-[color-mix(in_oklab,var(--demo-accent)_18%,transparent)] px-3 py-2">
              <Text className="text-xs font-semibold text-[var(--demo-accent)]">
                color-mix(in oklab, var(--demo-accent) 18%, transparent)
              </Text>
            </View>
          </View>
        </DemoCard>
      </DocSection>
    </ScrollView>
  );
}

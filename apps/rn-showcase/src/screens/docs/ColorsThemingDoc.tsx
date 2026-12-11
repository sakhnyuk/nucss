import React from 'react';
import { Text, View } from 'react-native';
import {
  CSSScope,
  useCSSVariable,
  useColorScheme,
  type ColorSchemePreference,
} from '@nucss/rn';
import { CssPressable } from '../../components/CssPressable';
import { DemoCard, DocLead, DocScreen, DocSection } from '../../components/DocPrimitives';
import { useAppTheme } from '../../theme/ThemeProvider';

const PLATFORM_ROLES = [
  'label',
  'secondary-label',
  'tertiary-label',
  'quaternary-label',
  'placeholder',
  'link',
  'accent',
  'on-accent',
  'separator',
  'background',
  'secondary-background',
  'tertiary-background',
  'grouped-background',
  'secondary-grouped-background',
  'fill',
  'secondary-fill',
  'system-red',
  'system-orange',
  'system-yellow',
  'system-green',
  'system-teal',
  'system-blue',
  'system-indigo',
  'system-purple',
  'system-pink',
  'system-gray',
] as const;

const CHART_VALUES = [44, 78, 56, 92, 68];

function ScopedVarReader() {
  const accent = useCSSVariable('--app-accent');
  return (
    <Text className="font-mono text-[11px] text-app-muted">
      {`useCSSVariable('--app-accent') inside CSSScope: ${String(accent)}`}
    </Text>
  );
}

export function ColorsThemingDoc() {
  const { preference, resolved, setPreference } = useAppTheme();
  const scheme = useColorScheme();
  const c1 = useCSSVariable('--chart-1');
  const c2 = useCSSVariable('--chart-2');
  const c3 = useCSSVariable('--chart-3');
  const c4 = useCSSVariable('--chart-4');
  const c5 = useCSSVariable('--chart-5');
  const rootBg = useCSSVariable('--app-bg');
  const chartColors = [c1, c2, c3, c4, c5];

  return (
    <DocScreen>
      <DocLead badge="Color 5 & Platform Roles">
        light-dark(), oklch(), color-mix(), all 26 native UIKit / Material 3 platform color
        variables, local .light / .dark islands via color-scheme, and JS access with
        documentElement + useCSSVariable.
      </DocLead>

      <DocSection
        title="App Theme (Light / Dark / System)"
        description="Calls setColorScheme() + updates documentElement.classList so CSS, native Tab Bar, and navigation headers stay in sync."
      >
        <DemoCard>
          <View className="flex flex-row gap-1.5 rounded-xl bg-app-surface-2 p-1">
            {(['system', 'light', 'dark'] as ColorSchemePreference[]).map((mode) => {
              const active = preference === mode;
              return (
                <CssPressable
                  key={mode}
                  onPress={() => setPreference(mode)}
                  className={
                    active
                      ? 'flex flex-1 items-center justify-center rounded-lg bg-app-surface py-2 shadow-sm'
                      : 'flex flex-1 items-center justify-center rounded-lg py-2'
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
      </DocSection>

      <DocSection title="oklch(), color-mix() & light-dark()">
        <DemoCard>
          <View className="grid grid-cols-3 gap-2">
            <View className="doc-fn-mix flex h-16 items-center justify-center rounded-xl p-2">
              <Text className="text-[11px] font-bold text-white text-center">color-mix()</Text>
            </View>
            <View className="doc-fn-oklch flex h-16 items-center justify-center rounded-xl p-2">
              <Text className="text-[11px] font-bold text-white text-center">oklch()</Text>
            </View>
            <View className="doc-fn-ld flex h-16 items-center justify-center rounded-xl border border-app-border p-2">
              <Text className="text-[11px] font-bold text-app-fg text-center">light-dark()</Text>
            </View>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="Local .light & .dark Theme Islands"
        description="Setting color-scheme + accent classes on any ancestor re-themes its entire subtree without React Context."
      >
        <DemoCard>
          <View className="light theme-blue flex flex-col gap-2 rounded-xl border border-app-border bg-app-bg p-3">
            <Text className="text-xs font-bold text-app-fg">.light.theme-blue island</Text>
            <View className="self-start rounded-lg bg-app-accent px-3 py-1">
              <Text className="text-xs font-bold text-app-accent-fg">Blue Primary</Text>
            </View>
            <View className="dark theme-rose mt-1 flex flex-col gap-2 rounded-lg border border-app-border bg-app-bg p-3">
              <Text className="text-xs font-bold text-app-fg">Nested .dark.theme-rose island</Text>
              <View className="self-start rounded-lg bg-app-accent px-3 py-1">
                <Text className="text-xs font-bold text-app-accent-fg">Rose Primary</Text>
              </View>
            </View>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="useCSSVariable & CSSScope"
        description="Read computed CSS variables in JS for charts or non-CSS native props; updates automatically when theme changes."
      >
        <DemoCard>
          <View className="flex h-28 flex-row items-end gap-2">
            {CHART_VALUES.map((val, i) => (
              <View
                key={i}
                className="flex-1 rounded-t-lg"
                style={{
                  height: `${val}%`,
                  backgroundColor: typeof chartColors[i] === 'string' ? chartColors[i] : '#6366f1',
                }}
              />
            ))}
          </View>
          <Text className="font-mono text-[11px] text-app-muted">
            {`useColorScheme(): ${scheme}\n--app-bg: ${String(rootBg)}\n--chart-1: ${String(c1)}`}
          </Text>
          <CSSScope className="theme-emerald rounded-lg border border-app-border bg-app-bg p-2.5">
            <ScopedVarReader />
          </CSSScope>
        </DemoCard>
      </DocSection>

      <DocSection
        title="All 26 Platform Color Roles"
        description="Resolved natively via var(--label) .. var(--system-gray) from UIKit semantic colors on iOS and Material 3 / dynamic colors on Android."
      >
        <DemoCard>
          <View className="grid grid-cols-2 gap-2">
            {PLATFORM_ROLES.map((role) => (
              <View
                key={role}
                className="flex flex-row items-center gap-2 rounded-lg border border-app-border bg-app-bg p-1.5"
              >
                <View
                  className={`doc-role-${role} size-6 shrink-0 rounded-md border border-black/15`}
                />
                <Text className="flex-1 text-[11px] font-mono text-app-fg" numberOfLines={1}>
                  {role}
                </Text>
              </View>
            ))}
          </View>
        </DemoCard>
      </DocSection>
    </DocScreen>
  );
}

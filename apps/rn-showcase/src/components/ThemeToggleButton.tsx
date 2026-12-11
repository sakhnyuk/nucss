import React from 'react';
import { Text } from 'react-native';
import { Monitor, Moon, Sun } from 'lucide-react-native';
import { useAppTheme } from '../theme/ThemeProvider';
import { CssPressable } from './CssPressable';

export function ThemeToggleButton({ lightOnDark = false }: { lightOnDark?: boolean }) {
  const { preference, resolved, cyclePreference } = useAppTheme();

  const iconColor = lightOnDark
    ? '#ffffff'
    : resolved === 'dark'
      ? '#f8fafc'
      : '#0f172a';

  const label = preference === 'system' ? 'Auto' : preference === 'dark' ? 'Dark' : 'Light';
  const Icon = preference === 'system' ? Monitor : preference === 'dark' ? Moon : Sun;

  return (
    <CssPressable
      onPress={cyclePreference}
      accessibilityLabel={`Switch theme (current: ${label})`}
      className={
        lightOnDark
          ? 'flex flex-row items-center gap-1.5 rounded-full bg-black/25 px-2.5 py-1 ios:bg-transparent ios:px-1 active:scale-95'
          : 'flex flex-row items-center gap-1.5 rounded-full border border-app-border bg-app-surface px-2.5 py-1 ios:border-0 ios:bg-transparent ios:px-1 active:scale-95'
      }
    >
      <Icon size={14} color={iconColor} strokeWidth={2.2} />
      <Text
        className={
          lightOnDark
            ? 'text-xs font-semibold text-white'
            : 'text-xs font-semibold text-app-fg'
        }
      >
        {label}
      </Text>
    </CssPressable>
  );
}

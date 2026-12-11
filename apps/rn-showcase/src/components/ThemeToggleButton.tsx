import React from 'react';
import { Text } from 'react-native';
import { Moon, Sun } from 'lucide-react-native';
import { useAppTheme } from '../theme/ThemeProvider';
import { CssPressable } from './CssPressable';

export function ThemeToggleButton({ lightOnDark = false }: { lightOnDark?: boolean }) {
  const { resolved, setPreference } = useAppTheme();

  const isDark = resolved === 'dark';
  const iconColor = lightOnDark ? '#ffffff' : isDark ? '#f8fafc' : '#0f172a';
  const label = isDark ? 'Dark' : 'Light';
  const Icon = isDark ? Moon : Sun;

  return (
    <CssPressable
      onPress={() => setPreference(isDark ? 'light' : 'dark')}
      accessibilityLabel={`Switch to ${isDark ? 'Light' : 'Dark'} mode`}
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

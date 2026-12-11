import React, { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from 'react';
import {
  documentElement,
  getColorSchemePreference,
  setColorScheme,
  useColorScheme,
  type ColorSchemeName,
  type ColorSchemePreference,
} from '@nucss/rn';

export interface AppThemeContextValue {
  preference: ColorSchemePreference;
  resolved: ColorSchemeName;
  setPreference: (next: ColorSchemePreference) => void;
  cyclePreference: () => void;
}

const AppThemeContext = createContext<AppThemeContextValue | undefined>(undefined);

const CYCLE_ORDER: ColorSchemePreference[] = ['system', 'light', 'dark'];

export function AppThemeProvider({ children }: { children: ReactNode }) {
  const [preference, setPreferenceState] = useState<ColorSchemePreference>(() =>
    getColorSchemePreference(),
  );
  const resolved = useColorScheme();

  useEffect(() => {
    documentElement.classList.toggle('dark', resolved === 'dark');
  }, [resolved]);

  const setPreference = useCallback((next: ColorSchemePreference) => {
    setPreferenceState(next);
    setColorScheme(next);
  }, []);

  const cyclePreference = useCallback(() => {
    const idx = CYCLE_ORDER.indexOf(preference);
    const next = CYCLE_ORDER[(idx + 1) % CYCLE_ORDER.length]!;
    setPreference(next);
  }, [preference, setPreference]);

  const value = useMemo<AppThemeContextValue>(
    () => ({ preference, resolved, setPreference, cyclePreference }),
    [preference, resolved, setPreference, cyclePreference],
  );

  return <AppThemeContext.Provider value={value}>{children}</AppThemeContext.Provider>;
}

export function useAppTheme(): AppThemeContextValue {
  const ctx = useContext(AppThemeContext);
  if (ctx === undefined) {
    throw new Error('useAppTheme must be used inside AppThemeProvider');
  }
  return ctx;
}

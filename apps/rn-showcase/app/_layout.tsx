import '../src/global.css';
import React, { useEffect } from 'react';
import { DarkTheme, DefaultTheme, ThemeProvider as NavThemeProvider } from 'expo-router/react-navigation';
import { Stack } from 'expo-router';
import { KeyboardProvider } from 'react-native-keyboard-controller';
import { SafeAreaProvider, useSafeAreaInsets } from 'react-native-safe-area-context';
import { setSafeAreaInsets } from '@nucss/rn';
import { AppThemeProvider, useAppTheme } from '../src/theme/ThemeProvider';

function SafeAreaSync() {
  const insets = useSafeAreaInsets();
  useEffect(() => {
    setSafeAreaInsets(insets);
  }, [insets.top, insets.right, insets.bottom, insets.left]);
  return null;
}

function NavigationRoot() {
  const { resolved } = useAppTheme();
  return (
    <NavThemeProvider value={resolved === 'dark' ? DarkTheme : DefaultTheme}>
      <Stack
        screenOptions={{
          headerShown: false,
          statusBarStyle: resolved === 'dark' ? 'light' : 'dark',
        }}
      >
        <Stack.Screen name="(tabs)" />
      </Stack>
    </NavThemeProvider>
  );
}

export default function RootLayout() {
  return (
    <SafeAreaProvider>
      <SafeAreaSync />
      <KeyboardProvider>
        <AppThemeProvider>
          <NavigationRoot />
        </AppThemeProvider>
      </KeyboardProvider>
    </SafeAreaProvider>
  );
}

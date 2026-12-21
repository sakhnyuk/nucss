import React from 'react';
import { Platform } from 'react-native';
import { Stack } from 'expo-router';
import { ThemeToggleButton } from '../../../src/components/ThemeToggleButton';

export const unstable_settings = { initialRouteName: 'index' };

export default function ScreensStackLayout() {
  return (
    <Stack screenOptions={{ headerBackButtonDisplayMode: 'minimal' }}>
      <Stack.Screen
        name="index"
        options={{
          title: 'Screens',
          headerLargeTitle: true,
          headerRight: () => <ThemeToggleButton />,
        }}
      />
      <Stack.Screen
        name="radio"
        options={{
          title: 'FM radio',
          headerRight: () => <ThemeToggleButton />,
        }}
      />
      <Stack.Screen
        name="boarding-pass"
        options={{
          title: 'Boarding pass',
          headerRight: () => <ThemeToggleButton />,
        }}
      />
      <Stack.Screen
        name="weather"
        options={{
          title: 'Weather',
          headerTransparent: Platform.OS === 'ios',
          headerTintColor: Platform.OS === 'ios' ? '#ffffff' : undefined,
          headerTitleStyle: Platform.OS === 'ios' ? { color: '#ffffff' } : undefined,
          headerRight: () => <ThemeToggleButton lightOnDark={Platform.OS === 'ios'} />,
        }}
      />
      <Stack.Screen
        name="chat/index"
        options={{
          title: 'Chat',
          headerRight: () => <ThemeToggleButton />,
        }}
      />
      <Stack.Screen
        name="chat/[id]"
        options={{
          title: 'Thread',
          headerRight: () => <ThemeToggleButton />,
        }}
      />
      <Stack.Screen
        name="wallet"
        options={{
          title: 'Wallet',
          headerRight: () => <ThemeToggleButton />,
        }}
      />
      <Stack.Screen
        name="day"
        options={{
          title: 'Day',
          headerRight: () => <ThemeToggleButton />,
        }}
      />
      <Stack.Screen
        name="training"
        options={{
          title: 'Training',
          headerRight: () => <ThemeToggleButton />,
        }}
      />
    </Stack>
  );
}

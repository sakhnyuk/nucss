import React from 'react';
import { Stack } from 'expo-router';
import { ThemeToggleButton } from '../../../src/components/ThemeToggleButton';

export default function DocsStackLayout() {
  return (
    <Stack screenOptions={{ headerBackButtonDisplayMode: 'minimal' }}>
      <Stack.Screen
        name="index"
        options={{
          title: 'Docs',
          headerLargeTitle: true,
          headerRight: () => <ThemeToggleButton />,
        }}
      />
      <Stack.Screen
        name="[slug]"
        options={{
          title: 'CSS Feature',
          headerRight: () => <ThemeToggleButton />,
        }}
      />
    </Stack>
  );
}

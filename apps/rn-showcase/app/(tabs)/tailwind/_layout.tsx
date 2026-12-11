import React from 'react';
import { Stack } from 'expo-router';
import { ThemeToggleButton } from '../../../src/components/ThemeToggleButton';

export default function TailwindStackLayout() {
  return (
    <Stack>
      <Stack.Screen
        name="index"
        options={{
          title: 'Tailwind CSS 4',
          headerLargeTitle: true,
          headerRight: () => <ThemeToggleButton />,
        }}
      />
    </Stack>
  );
}

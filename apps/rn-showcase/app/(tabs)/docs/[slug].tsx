import React from 'react';
import { Stack, useLocalSearchParams } from 'expo-router';
import { findDocEntry } from '../../../src/screens/docs';

export default function DocDetailRoute() {
  const { slug } = useLocalSearchParams<{ slug?: string }>();
  const entry = findDocEntry(slug);
  const Page = entry.Component;
  return (
    <>
      <Stack.Screen options={{ title: entry.title }} />
      <Page />
    </>
  );
}

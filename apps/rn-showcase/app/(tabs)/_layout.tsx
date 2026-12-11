import React from 'react';
import { NativeTabs } from 'expo-router/native-tabs';

export default function TabsLayout() {
  return (
    <NativeTabs>
      <NativeTabs.Trigger name="screens">
        <NativeTabs.Trigger.Label>Screens</NativeTabs.Trigger.Label>
        <NativeTabs.Trigger.Icon
          sf={{ default: 'rectangle.stack', selected: 'rectangle.stack.fill' }}
          md="layers"
        />
      </NativeTabs.Trigger>
      <NativeTabs.Trigger name="tailwind">
        <NativeTabs.Trigger.Label>Tailwind</NativeTabs.Trigger.Label>
        <NativeTabs.Trigger.Icon
          sf={{ default: 'paintbrush', selected: 'paintbrush.fill' }}
          md="palette"
        />
      </NativeTabs.Trigger>
      <NativeTabs.Trigger name="docs">
        <NativeTabs.Trigger.Label>Docs</NativeTabs.Trigger.Label>
        <NativeTabs.Trigger.Icon
          sf={{ default: 'book', selected: 'book.fill' }}
          md="menu_book"
        />
      </NativeTabs.Trigger>
    </NativeTabs>
  );
}

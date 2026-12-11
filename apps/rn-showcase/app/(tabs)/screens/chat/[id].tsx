import React from 'react';
import { Stack, useLocalSearchParams } from 'expo-router';
import { ChatThreadScreen } from '../../../../src/screens/blocks/chat/Chat';
import { chats } from '../../../../src/screens/blocks/chat/data';

export default function ChatThreadRoute() {
  const { id } = useLocalSearchParams<{ id?: string }>();
  const chat = chats.find((c) => c.id === id) ?? chats[0]!;
  return (
    <>
      <Stack.Screen options={{ title: chat.title }} />
      <ChatThreadScreen chatId={chat.id} />
    </>
  );
}

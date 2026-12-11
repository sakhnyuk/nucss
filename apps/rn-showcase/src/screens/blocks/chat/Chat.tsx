import React, { useEffect, useRef, useState } from 'react';
import {
  Image,
  KeyboardAvoidingView,
  Platform,
  ScrollView,
  StyleSheet,
  Text,
  TextInput,
  View,
} from 'react-native';
import { useRouter } from 'expo-router';
import {
  KeyboardChatScrollView,
  useReanimatedKeyboardAnimation,
} from 'react-native-keyboard-controller';
import Animated, { useAnimatedStyle } from 'react-native-reanimated';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { BlockIcon } from '../../../components/BlockIcon';
import { CssPressable } from '../../../components/CssPressable';
import { useAppTheme } from '../../../theme/ThemeProvider';
import { chats, people, preview, type Chat, type Item, type Message } from './data';
import './chat.css';

const lakePhoto = require('./lake.webp');
const pc = (n: number): `${number}%` => `${n}%`;

function Avatar({ who, className }: { who: string; className?: string }) {
  const p = people[who]!;
  return (
    <View
      className={`ch-avatar ch-hue-${String(p.hue)}${className === undefined ? '' : ` ${className}`}`}
    >
      <Text className="ch-avatar-text">{p.initials}</Text>
    </View>
  );
}

function ChatRow({ chat, onPress }: { chat: Chat; onPress: () => void }) {
  return (
    <CssPressable className="ch-row" onPress={onPress}>
      {chat.with.length > 1 ? (
        <View className="ch-group-avatar">
          <Avatar who={chat.with[0]!} className="ch-avatar-back" />
          <Avatar who={chat.with[1]!} className="ch-avatar-front" />
        </View>
      ) : (
        <Avatar who={chat.with[0]!} className="ch-avatar-row" />
      )}
      <View className="ch-row-text">
        <View className="ch-row-top">
          <Text className="ch-row-title">{chat.title}</Text>
          <Text className="ch-row-time" data-unread={chat.unread === undefined ? undefined : ''}>
            {chat.time}
          </Text>
        </View>
        <View className="ch-row-bottom">
          <Text className="ch-row-preview" numberOfLines={2}>
            {preview(chat)}
          </Text>
          {chat.unread === undefined ? null : (
            <View className="ch-badge" data-muted={chat.muted === true ? '' : undefined}>
              <Text className="ch-badge-text">{String(chat.unread)}</Text>
            </View>
          )}
        </View>
      </View>
    </CssPressable>
  );
}

export function ChatListScreen() {
  const router = useRouter();
  const { resolved } = useAppTheme();
  const [query, setQuery] = useState('');
  const mutedColor = resolved === 'dark' ? '#9ca3af' : '#6b7280';
  const shown = chats.filter((c) => c.title.toLowerCase().includes(query.trim().toLowerCase()));

  return (
    <View className="ch-screen">
      <ScrollView className="ch-scroll" contentInsetAdjustmentBehavior="automatic">
        <View className="ch-root ch-list">
          <View className="ch-search">
            <BlockIcon name="search" size={16} color={mutedColor} />
            <TextInput
              className="ch-search-input"
              placeholder="Search"
              placeholderTextColor={mutedColor}
              value={query}
              onChangeText={setQuery}
            />
          </View>
          <View className="ch-rows">
            {shown.map((chat) => (
              <ChatRow
                key={chat.id}
                chat={chat}
                onPress={() => router.push(`/(tabs)/screens/chat/${chat.id}`)}
              />
            ))}
            {shown.length === 0 ? (
              <Text className="ch-empty">{`No chats match “${query.trim()}”.`}</Text>
            ) : null}
          </View>
        </View>
      </ScrollView>
    </View>
  );
}

export type Run = { from: string; messages: (Message & { isNew?: boolean })[] };

type ThreadRow =
  | { key: string; type: 'day'; label: string }
  | { key: string; type: 'run'; run: Run }
  | { key: string; type: 'typing'; who: string };

interface VoteState {
  chosen: number | undefined;
  vote: (option: number) => void;
}

function groupRows(items: (Item & { isNew?: boolean })[]): ThreadRow[] {
  const out: ThreadRow[] = [];
  for (const item of items) {
    if (item.kind === 'day') {
      out.push({ key: item.id, type: 'day', label: item.label });
      continue;
    }
    const last = out[out.length - 1];
    if (last?.type === 'run' && last.run.from === item.from) {
      last.run.messages.push(item);
    } else {
      out.push({ key: item.id, type: 'run', run: { from: item.from, messages: [item] } });
    }
  }
  return out;
}

const bars = Array.from({ length: 30 }, (_, i) => 6 + ((i * 7919) % 17) + (i % 3) * 2);

function Bubble({ m, votes }: { m: Message; votes: VoteState }) {
  switch (m.kind) {
    case 'text':
      return (
        <View className="ch-bubble">
          {m.reply === undefined ? null : (
            <View className="ch-quote">
              <Text className="ch-quote-name">
                {m.reply.from === 'me' ? 'You' : people[m.reply.from]!.name.split(' ')[0]}
              </Text>
              <Text className="ch-quote-text" numberOfLines={2}>
                {m.reply.text}
              </Text>
            </View>
          )}
          <Text className="ch-text">{m.text}</Text>
        </View>
      );
    case 'photo':
      return (
        <View className="ch-bubble ch-photo">
          <Image source={lakePhoto} style={StyleSheet.absoluteFill} resizeMode="cover" />
          <View className="ch-photo-scrim">
            <Text className="ch-photo-caption">{m.caption}</Text>
          </View>
        </View>
      );
    case 'voice':
      return (
        <View className="ch-bubble ch-voice">
          <View className="ch-play">
            <View className="ch-play-triangle" />
          </View>
          <View className="ch-wave">
            {bars.map((h, i) => (
              <View
                key={String(i)}
                className="ch-wave-bar"
                data-played={i < 11 ? '' : undefined}
                style={{ height: h }}
              />
            ))}
          </View>
          <Text className="ch-voice-time">{`0:${String(m.seconds).padStart(2, '0')}`}</Text>
        </View>
      );
    case 'poll': {
      const total = m.options.reduce((n, o, i) => n + o.votes + (votes.chosen === i ? 1 : 0), 0);
      return (
        <View className="ch-bubble ch-poll">
          <Text className="ch-poll-question">{m.question}</Text>
          <Text className="ch-poll-hint">Tap an answer to vote</Text>
          {m.options.map((o, i) => {
            const n = o.votes + (votes.chosen === i ? 1 : 0);
            return (
              <CssPressable
                key={o.label}
                className="ch-option"
                data-chosen={votes.chosen === i ? '' : undefined}
                onPress={() => votes.vote(i)}
              >
                <View
                  className="ch-option-fill"
                  style={{ width: pc(total === 0 ? 0 : (n / total) * 100) }}
                />
                <View className="ch-option-check">
                  <View className="ch-option-check-icon">
                    <BlockIcon name="check-check" size={11} color="#ffffff" />
                  </View>
                </View>
                <Text className="ch-option-label">{o.label}</Text>
                <Text className="ch-option-votes">{String(n)}</Text>
              </CssPressable>
            );
          })}
          <Text className="ch-poll-total">{`${String(total)} votes`}</Text>
        </View>
      );
    }
  }
}

function RunCell({
  run,
  group,
  votes,
  accentColor,
}: {
  run: Run;
  group: boolean;
  votes: VoteState;
  accentColor: string;
}) {
  const me = run.from === 'me';
  const last = run.messages[run.messages.length - 1]!;
  return (
    <View className={`ch-cell ch-run ${me ? 'ch-me' : 'ch-them'}`}>
      {!me && group ? <Text className="ch-name">{people[run.from]!.name.split(' ')[0]}</Text> : null}
      <View className="ch-run-body">
        {me ? null : <Avatar who={run.from} className="ch-avatar-run" />}
        <View className="ch-stack">
          {run.messages.map((m) => (
            <View key={m.id} className={`ch-msg${m.isNew === true ? ' ch-msg-new' : ''}`}>
              <Bubble m={m} votes={votes} />
              {m.kind === 'text' && m.reactions !== undefined ? (
                <View className="ch-reactions">
                  {m.reactions.map((r) => (
                    <View key={r.emoji} className="ch-reaction">
                      <Text className="ch-reaction-emoji">{r.emoji}</Text>
                      <Text className="ch-reaction-count">{String(r.count)}</Text>
                    </View>
                  ))}
                </View>
              ) : null}
            </View>
          ))}
        </View>
      </View>
      <View className="ch-meta">
        <Text className="ch-time">{last.time}</Text>
        {me ? <BlockIcon name="check-check" size={14} color={accentColor} /> : null}
      </View>
    </View>
  );
}

function TypingCell({ who }: { who: string }) {
  return (
    <View className="ch-cell ch-run ch-them ch-typing">
      <View className="ch-run-body">
        <Avatar who={who} className="ch-avatar-run" />
        <View className="ch-bubble ch-typing-bubble">
          <View className="ch-dot" />
          <View className="ch-dot ch-dot-2" />
          <View className="ch-dot ch-dot-3" />
        </View>
      </View>
    </View>
  );
}

export function ChatThreadScreen({ chatId }: { chatId?: string }) {
  const { resolved } = useAppTheme();
  const insets = useSafeAreaInsets();
  const chat = chats.find((c) => c.id === chatId) ?? chats[0]!;
  const [sent, setSent] = useState<Message[]>([]);
  const [chosen, setChosen] = useState<number | undefined>(undefined);
  const [draft, setDraft] = useState('');
  const scrollRef = useRef<React.ComponentRef<typeof ScrollView>>(null);
  const layoutHeightRef = useRef(0);
  const contentHeightRef = useRef(0);
  const userScrolledRef = useRef(false);
  const mountTimeRef = useRef(Date.now());
  const pendingSendScrollRef = useRef(false);
  const initialScrollTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const closedBottom = Platform.OS === 'ios' ? Math.max(insets.bottom + 4, 10) : 8;
  const keyboardOffset = Math.max(0, closedBottom - 8);
  const { height: keyboardHeight } = useReanimatedKeyboardAnimation();
  const composerAnimatedStyle = useAnimatedStyle(
    () => ({
      transform: [{ translateY: Math.min(-closedBottom, keyboardHeight.value - 8) }],
    }),
    [closedBottom],
  );

  useEffect(() => {
    return () => {
      if (initialScrollTimerRef.current !== null) {
        clearTimeout(initialScrollTimerRef.current);
      }
    };
  }, []);

  const mutedColor = resolved === 'dark' ? '#9ca3af' : '#6b7280';
  const accentColor = resolved === 'dark' ? '#a78bfa' : '#7c3aed';
  const group = chat.with.length > 1;
  const typing = group ? chat.with[1] : undefined;

  const votes: VoteState = {
    chosen,
    vote: (i) => setChosen((c) => (c === i ? undefined : i)),
  };

  const rows = groupRows([...chat.items, ...sent.map((m) => ({ ...m, isNew: true }))]);
  if (typing !== undefined) {
    rows.push({ key: `typing-${String(sent.length)}`, type: 'typing', who: typing });
  }

  const scheduleInitialScrollToBottom = () => {
    const lh = layoutHeightRef.current;
    const ch = contentHeightRef.current;
    if (lh <= 0 || ch <= 0 || ch <= lh) return;
    if (userScrolledRef.current || Date.now() - mountTimeRef.current >= 800) return;
    if (initialScrollTimerRef.current !== null) {
      clearTimeout(initialScrollTimerRef.current);
    }
    // Run after KeyboardChatScrollView's mount contentOffsetY effect flushes.
    initialScrollTimerRef.current = setTimeout(() => {
      initialScrollTimerRef.current = null;
      if (!userScrolledRef.current && contentHeightRef.current > layoutHeightRef.current) {
        scrollRef.current?.scrollToEnd({ animated: false });
      }
    }, 60);
  };

  const send = () => {
    const text = draft.trim();
    if (text === '') return;
    pendingSendScrollRef.current = true;
    setSent((s) => [
      ...s,
      { kind: 'text', id: `sent-${String(s.length)}`, from: 'me', text, time: 'Now' },
    ]);
    setDraft('');
  };

  return (
    <KeyboardAvoidingView enabled={false} className="ch-root ch-thread">
      <KeyboardChatScrollView
        ref={scrollRef}
        style={{ flex: 1 }}
        offset={keyboardOffset}
        keyboardLiftBehavior="always"
        keyboardDismissMode="interactive"
        keyboardShouldPersistTaps="handled"
        contentInsetAdjustmentBehavior="automatic"
        contentContainerStyle={{
          paddingTop: 8,
          paddingBottom: closedBottom + 58,
        }}
        onScrollBeginDrag={() => {
          userScrolledRef.current = true;
        }}
        onLayout={(e) => {
          const lh = e.nativeEvent.layout.height;
          if (lh > 0) {
            layoutHeightRef.current = lh;
            scheduleInitialScrollToBottom();
          }
        }}
        onContentSizeChange={(_w, h) => {
          if (h > 0) {
            contentHeightRef.current = h;
            if (pendingSendScrollRef.current) {
              pendingSendScrollRef.current = false;
              requestAnimationFrame(() => scrollRef.current?.scrollToEnd({ animated: true }));
            } else {
              scheduleInitialScrollToBottom();
            }
          }
        }}
      >
        {rows.map((item) => {
          if (item.type === 'day') {
            return (
              <View key={item.key} className="ch-cell ch-day">
                <Text className="ch-day-label">{item.label}</Text>
              </View>
            );
          }
          if (item.type === 'typing') {
            return <TypingCell key={item.key} who={item.who} />;
          }
          return (
            <RunCell
              key={item.key}
              run={item.run}
              group={group}
              votes={votes}
              accentColor={accentColor}
            />
          );
        })}
      </KeyboardChatScrollView>
      <Animated.View
        style={[
          { position: 'absolute', left: 12, right: 12, bottom: 0 },
          composerAnimatedStyle,
        ]}
      >
        <View
          className="ch-composer"
          data-empty={draft.trim() === '' ? '' : undefined}
        >
          <CssPressable
            className="ch-round ch-attach"
            onPress={() => setDraft('See you at the lake!')}
          >
            <BlockIcon name="plus" size={18} color={mutedColor} />
          </CssPressable>
          <View className="ch-field">
            <TextInput
              className="ch-input"
              placeholder="Message"
              placeholderTextColor={mutedColor}
              value={draft}
              onChangeText={setDraft}
              onSubmitEditing={send}
              submitBehavior="submit"
              returnKeyType="send"
            />
            <BlockIcon name="smile" size={18} color={mutedColor} />
          </View>
          <CssPressable
            className="ch-round ch-send"
            onPress={send}
            accessibilityLabel={draft.trim() === '' ? 'Voice note' : 'Send message'}
          >
            <View className="ch-send-icon">
              <BlockIcon name="send-horizontal" size={16} color="#ffffff" />
            </View>
            <View className="ch-mic-icon">
              <BlockIcon name="mic" size={16} color="#ffffff" />
            </View>
          </CssPressable>
        </View>
      </Animated.View>
    </KeyboardAvoidingView>
  );
}

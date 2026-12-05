// A messenger drawn in CSS (chat.css): a list of chats, and a thread on NitroUI's List that opens at its newest
// message. Consecutive messages of one sender are a run: the run's first and last bubbles get the rounder corners by
// `:first-child` / `:last-child`, a message with reactions makes room for them by `:has()`, a sent message enters
// by `@starting-style`, and "typing" is three dots on staggered `@keyframes`. "Me" is a gradient in oklch. The photo
// is CC0 (LICENSE.md). Generated people and messages (data.ts).
import { useNavigation, useRoute } from 'nitro-ui-navigation'
import { createListDataSource, List, useKeyboardInset, useSafeAreaInsets, type ListItem } from 'nitro-ui-renderer'
import { ScrollView, Text, TextInput, View } from '@nucss/core'
import { useMemo, useRef, useState } from 'react'
import { Icon } from '../../kit/icon'
import { Pressable } from '../../kit/pressable'
import { appRoute, SourceRow } from '../app'
import { BlockIcon } from '../icons'
import { chats, people, preview, type Chat, type Item, type Message } from './data'
import './chat.css'

/** A percentage for an inline `layout` value. */
const pc = (n: number): `${number}%` => `${n}%`

function Avatar({ who, className }: { who: string; className?: string }) {
  const p = people[who]!
  return (
    <View className={`ch-avatar ch-hue-${String(p.hue)}${className === undefined ? '' : ` ${className}`}`}>
      <Text className="ch-avatar-text">{p.initials}</Text>
    </View>
  )
}

// MARK: The list of chats

function ChatRow({ chat, onPress }: { chat: Chat; onPress: () => void }) {
  return (
    <Pressable className="ch-row" onPress={onPress}>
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
          <Text className="ch-row-time" data-unread={chat.unread === undefined ? undefined : ''}>{chat.time}</Text>
        </View>
        <View className="ch-row-bottom">
          <Text className="ch-row-preview">{preview(chat)}</Text>
          {chat.unread === undefined ? null : (
            <View className="ch-badge" data-muted={chat.muted === true ? '' : undefined}>
              <Text className="ch-badge-text">{String(chat.unread)}</Text>
            </View>
          )}
        </View>
      </View>
    </Pressable>
  )
}

/** The app's first screen: the chats, a search field that filters them, the Source row. */
export function ChatList() {
  const insets = useSafeAreaInsets()
  const navigation = useNavigation<{ push(name: string, params: object): void }>()
  const [query, setQuery] = useState('')
  const shown = chats.filter((c) => c.title.toLowerCase().includes(query.trim().toLowerCase()))
  return (
    <View className="ch-screen" layout={{ paddingTop: insets.top }}>
      <ScrollView className="ch-scroll">
        <View className="ch-root ch-list">
          <View className="ch-search">
            <Icon name="search" className="ch-search-icon" />
            <TextInput className="ch-search-input" placeholder="Search" onTextChanged={(c) => setQuery(c.text)} />
          </View>
          <View className="ch-rows">
            {shown.map((chat) => (
              <ChatRow key={chat.id} chat={chat} onPress={() => navigation.push(appRoute('chat', 'thread'), { id: chat.id })} />
            ))}
            {shown.length === 0 ? <Text className="ch-empty">No chats match “{query.trim()}”.</Text> : null}
          </View>
          <SourceRow app="chat" />
        </View>
      </ScrollView>
    </View>
  )
}

// MARK: A thread

export type Run = { from: string; messages: (Message & { isNew?: boolean })[] }
/** The thread's row types: a day divider, a run, the typing indicator. */
type Rows = { day: { label: string }; run: { run: Run; group: boolean; votes: VoteState }; typing: { who: string } }

interface VoteState {
  chosen: number | undefined
  vote: (option: number) => void
}

/** Consecutive messages of one sender, between day dividers, are one run. */
function rows(items: (Item & { isNew?: boolean })[]): { key: string; type: 'day' | 'run'; item: Item | Run }[] {
  const out: { key: string; type: 'day' | 'run'; item: Item | Run }[] = []
  for (const item of items) {
    if (item.kind === 'day') {
      out.push({ key: item.id, type: 'day', item })
      continue
    }
    const last = out[out.length - 1]
    if (last?.type === 'run' && (last.item as Run).from === item.from) (last.item as Run).messages.push(item)
    else out.push({ key: item.id, type: 'run', item: { from: item.from, messages: [item] } })
  }
  return out
}

// A voice note's bars, heights in px from a fixed pattern.
const bars = Array.from({ length: 30 }, (_, i) => 6 + ((i * 7919) % 17) + (i % 3) * 2)

function Bubble({ m, votes }: { m: Message; votes: VoteState }) {
  switch (m.kind) {
    case 'text':
      return (
        <View className="ch-bubble">
          {m.reply === undefined ? null : (
            <View className="ch-quote">
              <Text className="ch-quote-name">{m.reply.from === 'me' ? 'You' : people[m.reply.from]!.name.split(' ')[0]}</Text>
              <Text className="ch-quote-text">{m.reply.text}</Text>
            </View>
          )}
          <Text className="ch-text">{m.text}</Text>
        </View>
      )
    case 'photo':
      return (
        <View className="ch-bubble ch-photo">
          <View className="ch-photo-scrim">
            <Text className="ch-photo-caption">{m.caption}</Text>
          </View>
        </View>
      )
    case 'voice':
      return (
        <View className="ch-bubble ch-voice">
          <View className="ch-play">
            <View className="ch-play-triangle" />
          </View>
          <View className="ch-wave">
            {bars.map((h, i) => (
              <View key={String(i)} className="ch-wave-bar" data-played={i < 11 ? '' : undefined} layout={{ height: h }} />
            ))}
          </View>
          <Text className="ch-voice-time">{`0:${String(m.seconds).padStart(2, '0')}`}</Text>
        </View>
      )
    case 'poll': {
      const total = m.options.reduce((n, o, i) => n + o.votes + (votes.chosen === i ? 1 : 0), 0)
      return (
        <View className="ch-bubble ch-poll">
          <Text className="ch-poll-question">{m.question}</Text>
          <Text className="ch-poll-hint">Tap an answer to vote</Text>
          {m.options.map((o, i) => {
            const n = o.votes + (votes.chosen === i ? 1 : 0)
            return (
              <Pressable key={o.label} className="ch-option" data-chosen={votes.chosen === i ? '' : undefined} onPress={() => votes.vote(i)}>
                <View className="ch-option-fill" layout={{ width: pc(total === 0 ? 0 : (n / total) * 100) }} />
                <View className="ch-option-check">
                  <BlockIcon name="check-check" className="ch-option-check-icon" />
                </View>
                <Text className="ch-option-label">{o.label}</Text>
                <Text className="ch-option-votes">{String(n)}</Text>
              </Pressable>
            )
          })}
          <Text className="ch-poll-total">{`${String(total)} votes`}</Text>
        </View>
      )
    }
  }
}

export function RunCell({ run, group, votes }: { run: Run; group: boolean; votes: VoteState }) {
  const me = run.from === 'me'
  const last = run.messages[run.messages.length - 1]!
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
        {me ? <BlockIcon name="check-check" className="ch-ticks" /> : null}
      </View>
    </View>
  )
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
  )
}

/** The thread screen (`chat-thread`): the chat in the route's params. */
export function Thread() {
  const route = useRoute()
  const chat = chats.find((c) => c.id === (route.params as { id?: string } | undefined)?.id) ?? chats[0]!
  const insets = useSafeAreaInsets()
  const keyboard = useKeyboardInset()
  const [sent, setSent] = useState<Message[]>([])
  const [chosen, setChosen] = useState<number | undefined>(undefined)
  const [draft, setDraft] = useState('')
  const input = useRef<{ setText(text: string): void } | null>(null)
  const group = chat.with.length > 1
  const typing = group ? chat.with[1] : undefined

  const votes: VoteState = { chosen, vote: (i) => setChosen((c) => (c === i ? undefined : i)) }
  const source = useMemo(() => createListDataSource<Rows>(), [])
  const data: ListItem<Rows>[] = rows([...chat.items, ...sent.map((m) => ({ ...m, isNew: true }))]).map((r) =>
    r.type === 'day'
      ? { key: r.key, type: 'day', data: { label: (r.item as { label: string }).label } }
      : { key: `${r.key}+${String((r.item as Run).messages.length)}`, type: 'run', data: { run: r.item as Run, group, votes } },
  )
  // The typing row's key changes with every message sent: a new key is a new anchor for the list, so a sent message
  // scrolls into view even after the user dragged (which ends the list's anchoring).
  if (typing !== undefined) data.push({ key: `typing-${String(sent.length)}`, type: 'typing', data: { who: typing } })
  source.replaceData(data)
  const last = data[data.length - 1]!

  const send = () => {
    const text = draft.trim()
    if (text === '') return
    setSent((s) => [...s, { kind: 'text', id: `sent-${String(s.length)}`, from: 'me', text, time: 'Now' }])
    setDraft('')
    input.current?.setText('')
  }

  return (
    <View className="ch-root ch-thread">
      <List
        dataSource={source}
        anchorItem={{ type: last.type, key: last.key, alignment: 1 }}
        estimatedItemSize={80}
        contentPadding={{ top: insets.top + 8, bottom: 12 }}
        layout={{ flex: 1 }}
        renderers={{
          day: ({ item }) => (
            <View className="ch-cell ch-day">
              <Text className="ch-day-label">{item.data.label}</Text>
            </View>
          ),
          run: ({ item }) => <RunCell {...item.data} />,
          typing: ({ item }) => <TypingCell who={item.data.who} />,
        }}
      />
      <View className="ch-composer" data-empty={draft.trim() === '' ? '' : undefined} layout={{ paddingBottom: insets.bottom + keyboard + 8 }}>
        <Pressable className="ch-round ch-attach">
          <BlockIcon name="plus" className="size-5" />
        </Pressable>
        <View className="ch-field">
          <TextInput ref={input as never} className="ch-input" placeholder="Message" onTextChanged={(c) => setDraft(c.text)} />
          <BlockIcon name="smile" className="ch-field-icon" />
        </View>
        <Pressable className="ch-round ch-send" onPress={send}>
          <BlockIcon name="send-horizontal" className="ch-send-icon" />
          <BlockIcon name="mic" className="ch-mic-icon" />
        </Pressable>
      </View>
    </View>
  )
}

/** The thread's title is its chat's. */
export function threadOptions({ route }: { route: { params?: object } }) {
  const id = (route.params as { id?: string } | undefined)?.id
  return { title: chats.find((c) => c.id === id)?.title ?? 'Chat' }
}

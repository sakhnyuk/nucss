// A new message, a reply or a draft, in the platform's sheet. The sheet's native bar can't hold buttons, so Cancel and
// Send are a row of the sheet's own. Send puts the message in Sent; closing the sheet any other way (Cancel, a swipe
// down, Back) keeps what was typed in Drafts, and an emptied draft is dropped.
import { useNavigation, useRoute } from 'nitro-ui-navigation'
import { useSafeAreaInsets } from 'nitro-ui-renderer'
import { ScrollView, Text, TextInput, View } from '@nucss/nitro-ui'
import { useEffect, useRef, useState } from 'react'
import { cn } from '../../kit/cn'
import { Pressable } from '../../kit/pressable'
import { useMail, useMailDispatch } from './MailStore'
import { startDraft, type ComposeParams, type Draft } from './store'

function Field({ label, defaultValue, placeholder, onChange }: { label: string; defaultValue: string; placeholder?: string; onChange: (text: string) => void }) {
  return (
    <View className="flex min-h-12 flex-row items-center gap-2 border-b border-border">
      <Text className="text-body text-muted-foreground">{label}</Text>
      <TextInput
        defaultValue={defaultValue}
        placeholder={placeholder}
        onTextChanged={(change) => onChange(change.text)}
        className="h-12 min-w-0 flex-1 bg-transparent text-body text-foreground placeholder:text-muted-foreground"
      />
    </View>
  )
}

export function Compose() {
  const navigation = useNavigation<{ goBack(): void }>()
  const params = useRoute().params as ComposeParams | undefined
  const insets = useSafeAreaInsets()
  const mail = useMail()
  const dispatch = useMailDispatch()
  // The fields are the inputs' own (typed text is not set back); this keeps what they hold.
  const [start] = useState(() => startDraft(mail, params))
  const draft = useRef<Draft>(start)
  const sent = useRef(false)
  const [canSend, setCanSend] = useState(start.to.trim() !== '')
  const set = (field: 'to' | 'subject' | 'body') => (text: string) => {
    draft.current = { ...draft.current, [field]: text }
    if (field === 'to') setCanSend(text.trim() !== '')
  }

  // However the sheet closes, unless it was sent, what it holds is kept as a draft.
  useEffect(
    () => () => {
      if (!sent.current) dispatch({ type: 'saveDraft', draft: draft.current, now: Date.now() })
    },
    [dispatch],
  )

  const send = () => {
    if (!canSend) return
    sent.current = true
    dispatch({ type: 'send', draft: draft.current, now: Date.now() })
    navigation.goBack()
  }

  return (
    <View className="flex min-h-0 flex-1 flex-col bg-background">
      <View className="mt-2 flex h-14 flex-row items-center justify-between border-b border-border px-3">
        <Pressable onPress={() => navigation.goBack()} className="flex h-11 items-center justify-center rounded-lg px-3 active:bg-accent">
          <Text className="text-body text-blue-500">Cancel</Text>
        </Pressable>
        <Text className="text-headline text-foreground">{start.replyTo !== undefined ? 'Reply' : start.id !== undefined ? 'Draft' : 'New Message'}</Text>
        <Pressable
          disabled={!canSend}
          onPress={send}
          aria-label="Send"
          className={cn('flex h-9 items-center justify-center rounded-full bg-blue-500 px-4 transition-[opacity,scale] duration-150 active:scale-95 disabled:opacity-40')}
        >
          <Text className="text-subheadline font-semibold text-white">Send</Text>
        </Pressable>
      </View>
      <ScrollView className="min-h-0 flex-1">
        <View className="flex flex-col px-4" layout={{ paddingBottom: insets.bottom + 24 }}>
          <Field label="To:" defaultValue={start.to} placeholder="name@example.com" onChange={set('to')} />
          <Field label="Subject:" defaultValue={start.subject} onChange={set('subject')} />
          <TextInput
            multiline
            defaultValue={start.body}
            placeholder="Write your message"
            onTextChanged={(change) => set('body')(change.text)}
            className="min-h-64 bg-transparent py-3 text-body text-foreground placeholder:text-muted-foreground"
          />
        </View>
      </ScrollView>
    </View>
  )
}

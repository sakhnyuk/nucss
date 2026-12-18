// A wallet drawn in CSS (wallet.css): a balance, round actions, a stack of cards whose materials are gradients only
// (brushed titanium, a woven midnight, an aurora, a guilloche), this month's spending as one segmented bar, and
// transactions. The cards overlap by negative margins (the layout, so each card takes presses where it is drawn); a
// press opens one: the card after it moves down (`[data-open] + .wl-card`, a margin transition), and holding a card
// tilts it in 3D (`:active`, `perspective()`). Generated data: no bank, no card network.
import { useSafeAreaInsets } from 'nitro-ui-renderer'
import { ScrollView, Text, View } from '@nucss/nitro-ui'
import { useState } from 'react'
import { Pressable } from '../../kit/pressable'
import { SourceRow } from '../app'
import { BlockIcon, type BlockIconName } from '../icons'
import './wallet.css'

/** A percentage for an inline `layout` value. */
const pc = (n: number): `${number}%` => `${n}%`

const cards = [
  { id: 'titanium', name: 'Everyday', last4: '4821', expires: '09/29', kind: 'Debit' },
  { id: 'weave', name: 'Travel', last4: '7730', expires: '02/28', kind: 'Credit' },
  { id: 'aurora', name: 'Shared', last4: '1094', expires: '11/27', kind: 'Debit' },
  { id: 'guilloche', name: 'Online', last4: '5562', expires: '06/26', kind: 'Virtual' },
] as const

const spending = [
  { id: 'food', label: 'Food & drink', amount: 412, color: 'wl-c-food' },
  { id: 'travel', label: 'Transport', amount: 236, color: 'wl-c-travel' },
  { id: 'shop', label: 'Shopping', amount: 318, color: 'wl-c-shop' },
  { id: 'home', label: 'Home', amount: 540, color: 'wl-c-home' },
  { id: 'other', label: 'Other', amount: 94, color: 'wl-c-other' },
]

const transactions: { name: string; detail: string; amount: number; icon: BlockIconName; color: string }[] = [
  { name: 'Corner Café', detail: 'Food & drink · 8:42', amount: -4.8, icon: 'coffee', color: 'wl-c-food' },
  { name: 'City Rail', detail: 'Transport · 8:05', amount: -2.6, icon: 'train-front', color: 'wl-c-travel' },
  { name: 'Salary', detail: 'Income · Yesterday', amount: 2850, icon: 'arrow-down-left', color: 'wl-c-in' },
  { name: 'Market Hall', detail: 'Food & drink · Yesterday', amount: -38.15, icon: 'utensils', color: 'wl-c-food' },
  { name: 'Northside Books', detail: 'Shopping · Tue', amount: -24.9, icon: 'book-open', color: 'wl-c-shop' },
  { name: 'Car share', detail: 'Transport · Mon', amount: -17.4, icon: 'car', color: 'wl-c-travel' },
  { name: 'Hardware store', detail: 'Home · Mon', amount: -61.2, icon: 'shopping-bag', color: 'wl-c-home' },
]

const money = (n: number) => {
  const [whole, cents] = Math.abs(n).toFixed(2).split('.')
  return `${n < 0 ? '−' : '+'}€${whole!.replace(/\B(?=(\d{3})+(?!\d))/g, ',')}.${cents!}`
}

function Card({ card, open, onPress }: { card: (typeof cards)[number]; open: boolean; onPress: () => void }) {
  return (
    <Pressable className={`wl-card wl-card-${card.id}`} data-open={open ? '' : undefined} onPress={onPress}>
      <View className="wl-card-top">
        <Text className="wl-card-name">{card.name}</Text>
        <BlockIcon name="nfc" className="wl-card-nfc" />
      </View>
      <View className="wl-chip">
        <View className="wl-chip-grooves" />
      </View>
      <Text className="wl-card-number">{`••••  ••••  ••••  ${card.last4}`}</Text>
      <View className="wl-card-bottom">
        <Text className="wl-card-holder">Inês Almeida</Text>
        <Text className="wl-card-meta">{`${card.kind} · ${card.expires}`}</Text>
      </View>
    </Pressable>
  )
}

export function Wallet() {
  const [open, setOpen] = useState<string | undefined>(undefined)
  const total = spending.reduce((n, s) => n + s.amount, 0)
  return (
    <View className="wl">
      <View className="wl-balance">
        <Text className="wl-label">Balance</Text>
        <Text className="wl-amount">
          €4,218<Text className="wl-cents">.52</Text>
        </Text>
        <View className="wl-trend">
          <BlockIcon name="trending-up" className="wl-trend-icon" />
          <Text className="wl-trend-text">€320 more than last month</Text>
        </View>
      </View>
      <View className="wl-actions">
        {(
          [
            ['plus', 'Add'],
            ['arrow-up-right', 'Send'],
            ['arrow-down-left', 'Request'],
            ['ellipsis', 'More'],
          ] as const
        ).map(([icon, label]) => (
          <Pressable key={label} className="wl-action">
            <View className="wl-action-circle">
              <BlockIcon name={icon} className="wl-action-icon" />
            </View>
            <Text className="wl-action-label">{label}</Text>
          </Pressable>
        ))}
      </View>
      <View className="wl-section">
        <View className="wl-section-head">
          <Text className="wl-section-title">Cards</Text>
          <Text className="wl-section-note">Tap to open, hold to tilt</Text>
        </View>
        <View className="wl-stack">
          {cards.map((c) => (
            <Card key={c.id} card={c} open={open === c.id} onPress={() => setOpen((o) => (o === c.id ? undefined : c.id))} />
          ))}
        </View>
      </View>
      <View className="wl-section">
        <View className="wl-section-head">
          <Text className="wl-section-title">This month</Text>
          <Text className="wl-section-value">{money(-total).slice(1)}</Text>
        </View>
        <View className="wl-panel">
          <View className="wl-bar">
            {spending.map((s) => (
              <View key={s.id} className={`wl-bar-part ${s.color}`} layout={{ width: pc((s.amount / total) * 100) }} />
            ))}
          </View>
          <View className="wl-legend">
            {spending.map((s) => (
              <View key={s.id} className="wl-legend-row">
                <View className={`wl-dot ${s.color}`} />
                <Text className="wl-legend-label">{s.label}</Text>
                <Text className="wl-legend-amount">{`€${String(s.amount)}`}</Text>
              </View>
            ))}
          </View>
        </View>
      </View>
      <View className="wl-section">
        <View className="wl-section-head">
          <Text className="wl-section-title">Transactions</Text>
        </View>
        <View className="wl-panel wl-tx-list">
          {transactions.map((t) => (
            <View key={t.name} className="wl-tx">
              <View className={`wl-tx-icon ${t.color}`}>
                <BlockIcon name={t.icon} className="wl-tx-glyph" />
              </View>
              <View className="wl-tx-text">
                <Text className="wl-tx-name">{t.name}</Text>
                <Text className="wl-tx-detail">{t.detail}</Text>
              </View>
              <Text className="wl-tx-amount" data-in={t.amount > 0 ? '' : undefined}>{money(t.amount)}</Text>
            </View>
          ))}
        </View>
      </View>
    </View>
  )
}

/** The app's screen: the wallet, then the Source row. */
export function WalletApp() {
  const insets = useSafeAreaInsets()
  return (
    <View className="wl-screen" layout={{ paddingTop: insets.top }}>
      <ScrollView className="wl-scroll">
        <Wallet />
        <View className="wl-source">
          <SourceRow app="wallet" />
        </View>
      </ScrollView>
    </View>
  )
}

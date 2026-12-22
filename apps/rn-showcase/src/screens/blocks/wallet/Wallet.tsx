import React, { useState } from 'react';
import { ScrollView, Text, View } from 'react-native';
import { BlockIcon } from '../../../components/BlockIcon';
import { CssPressable } from '../../../components/CssPressable';
import { useAppTheme } from '../../../theme/ThemeProvider';
import { actions, cards, categoryIconColor, money, spending, transactions } from './data';
import './wallet.css';

const pc = (n: number): `${number}%` => `${n}%`;

function Card({
  card,
  open,
  onPress,
}: {
  card: (typeof cards)[number];
  open: boolean;
  onPress: () => void;
}) {
  const nfcColor = card.id === 'titanium' ? '#3a3d46' : '#fdfdfd';
  return (
    <CssPressable
      className={`wl-card wl-card-${card.id}`}
      data-open={open ? '' : undefined}
      onPress={onPress}
    >
      <View className="wl-card-top">
        <Text className="wl-card-name">{card.name}</Text>
        <BlockIcon name="nfc" size={20} color={nfcColor} />
      </View>
      <View className="wl-chip">
        <View className="wl-chip-grooves" />
      </View>
      <Text className="wl-card-number">{`••••  ••••  ••••  ${card.last4}`}</Text>
      <View className="wl-card-bottom">
        <Text className="wl-card-holder">Inês Almeida</Text>
        <Text className="wl-card-meta">{`${card.kind} · ${card.expires}`}</Text>
      </View>
    </CssPressable>
  );
}

export function WalletScreen() {
  const { resolved } = useAppTheme();
  const [open, setOpen] = useState<string | undefined>(undefined);
  const total = spending.reduce((n, s) => n + s.amount, 0);
  const inkColor = resolved === 'dark' ? '#f1f5f9' : '#1e293b';
  const upColor = resolved === 'dark' ? '#4ade80' : '#15803d';

  return (
    <View className="wl-screen">
      <ScrollView
        className="wl-scroll"
        contentInsetAdjustmentBehavior="automatic"
        contentContainerStyle={{ paddingBottom: 88 }}
      >
        <View className="wl">
          <View className="wl-balance">
            <Text className="wl-label">Balance</Text>
            <Text className="wl-amount">
              €4,218<Text className="wl-cents">.52</Text>
            </Text>
            <View className="wl-trend">
              <BlockIcon name="trending-up" size={14} color={upColor} />
              <Text className="wl-trend-text">€320 more than last month</Text>
            </View>
          </View>
          <View className="wl-actions">
            {actions.map(([icon, label]) => (
              <CssPressable key={label} className="wl-action">
                <View className="wl-action-circle">
                  <BlockIcon name={icon} size={20} color={inkColor} />
                </View>
                <Text className="wl-action-label">{label}</Text>
              </CssPressable>
            ))}
          </View>
          <View className="wl-section">
            <View className="wl-section-head">
              <Text className="wl-section-title">Cards</Text>
              <Text className="wl-section-note">Tap to open, hold to tilt</Text>
            </View>
            <View className="wl-stack">
              {cards.map((c) => (
                <Card
                  key={c.id}
                  card={c}
                  open={open === c.id}
                  onPress={() => setOpen((o) => (o === c.id ? undefined : c.id))}
                />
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
                  <View
                    key={s.id}
                    className={`wl-bar-part ${s.color}`}
                    style={{ width: pc((s.amount / total) * 100) }}
                  />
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
                    <BlockIcon
                      name={t.icon}
                      size={19}
                      color={categoryIconColor[t.color] ?? inkColor}
                    />
                  </View>
                  <View className="wl-tx-text">
                    <Text className="wl-tx-name">{t.name}</Text>
                    <Text className="wl-tx-detail">{t.detail}</Text>
                  </View>
                  <Text className="wl-tx-amount" data-in={t.amount > 0 ? '' : undefined}>
                    {money(t.amount)}
                  </Text>
                </View>
              ))}
            </View>
          </View>
        </View>
      </ScrollView>
    </View>
  );
}

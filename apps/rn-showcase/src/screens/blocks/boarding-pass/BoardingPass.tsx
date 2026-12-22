import React, { useState } from 'react';
import { Image, ScrollView, StyleSheet, Text, View } from 'react-native';
import { BlockIcon } from '../../../components/BlockIcon';
import { CssPressable } from '../../../components/CssPressable';
import { useAppTheme } from '../../../theme/ThemeProvider';
import { legs, passenger, type Leg } from './data';
import './boarding-pass.css';

const lisbonPhoto = require('./lisbon.webp');

function Field({
  area,
  label,
  value,
  big,
  accent,
  note,
}: {
  area: string;
  label: string;
  value: string;
  big?: boolean;
  accent?: boolean;
  note?: string;
}) {
  return (
    <View className={`bp-field bp-f-${area}`}>
      <Text className="bp-label">{label}</Text>
      <Text
        className={`bp-value${big === true ? ' bp-value-big' : ''}${accent === true ? ' bp-value-accent' : ''}`}
      >
        {value}
      </Text>
      {note === undefined ? null : <Text className="bp-note">{note}</Text>}
    </View>
  );
}

function Pass({
  leg,
  pos,
  accentColor,
  onPress,
}: {
  leg: Leg;
  pos: number;
  accentColor: string;
  onPress: () => void;
}) {
  return (
    <CssPressable className="bp-pass" data-pos={String(pos)} onPress={onPress}>
      <View className="bp-ticket">
        <View className={`bp-band bp-band-${leg.band}`}>
          {leg.band === 'photo' ? (
            <>
              <Image source={lisbonPhoto} style={StyleSheet.absoluteFill} resizeMode="cover" />
              <View className="bp-band-scrim" />
            </>
          ) : null}
          <View className="bp-band-content">
            <View className="bp-band-top">
              <Text className="bp-band-kicker">Boarding pass</Text>
              <Text className="bp-band-flight">Flight {leg.flight}</Text>
            </View>
            <View>
              <Text className="bp-band-city">{leg.to.city}</Text>
              <Text className="bp-band-country">{leg.to.country}</Text>
            </View>
          </View>
        </View>
        <View className="bp-body">
          <View className="bp-route">
            <View className="bp-end">
              <Text className="bp-code">{leg.from.code}</Text>
              <Text className="bp-city">{leg.from.city}</Text>
            </View>
            <View className="bp-flight">
              <View className="bp-arc">
                <View className="bp-arm">
                  <View className="bp-plane">
                    <BlockIcon name="plane" size={14} color={accentColor} />
                  </View>
                </View>
              </View>
              <Text className="bp-duration">{leg.duration}</Text>
            </View>
            <View className="bp-end bp-end-to">
              <Text className="bp-code">{leg.to.code}</Text>
              <Text className="bp-city">{leg.to.city}</Text>
            </View>
          </View>
          <View className="bp-fields">
            <Field area="passenger" label="Passenger" value={passenger} />
            <Field area="seat" label="Seat" value={leg.seat} big />
            <Field area="gate" label="Gate" value={leg.gate} accent note={leg.gateNote} />
            <Field area="boards" label="Boards" value={leg.boards} />
            <Field area="group" label="Group" value={leg.group} />
            <Field area="date" label="Date" value={leg.day} />
            <Field area="departs" label="Departs" value={leg.departs} />
            <Field area="arrives" label="Arrives" value={leg.arrives} />
          </View>
        </View>
        <View className="bp-tear" />
        <View className="bp-stub">
          <View className="bp-code-panel">
            <View className="bp-barcode" />
            <Text className="bp-ref">{`${leg.ref} · ${leg.flight} · ${leg.seat}`}</Text>
          </View>
        </View>
      </View>
    </CssPressable>
  );
}

export function BoardingPassScreen() {
  const { resolved } = useAppTheme();
  const [order, setOrder] = useState(() => legs.map((l) => l.id));
  const front = legs.find((l) => l.id === order[0])!;
  const toFront = (id: string) => setOrder((o) => [id, ...o.filter((x) => x !== id)]);
  const accentColor = resolved === 'dark' ? '#e59f5c' : '#d4602c';
  const mutedColor = resolved === 'dark' ? '#9ca3af' : '#6b7280';

  return (
    <View className="bp-screen">
      <ScrollView className="bp-scroll" contentInsetAdjustmentBehavior="automatic">
        <View className="bp">
          <View className="bp-head">
            <Text className="bp-kicker">Trip · 3 flights</Text>
            <Text className="bp-title">Lisbon and Madeira</Text>
          </View>
          <View className="bp-stack">
            {legs.map((leg) => (
              <Pass
                key={leg.id}
                leg={leg}
                pos={order.indexOf(leg.id)}
                accentColor={accentColor}
                onPress={() => toFront(leg.id)}
              />
            ))}
          </View>
          <View className="bp-section">
            <Text className="bp-section-title">Before you fly</Text>
            <View className="bp-card">
              {front.notes.map((n) => (
                <View key={n.title} className="bp-note-row">
                  <View className="bp-note-icon">
                    <BlockIcon name={n.icon} size={18} color={accentColor} />
                  </View>
                  <View className="bp-note-text">
                    <Text className="bp-note-title">{n.title}</Text>
                    <Text className="bp-note-detail">{n.detail}</Text>
                  </View>
                </View>
              ))}
            </View>
          </View>
          <View className="bp-section">
            <Text className="bp-section-title">Trip</Text>
            <View className="bp-trip">
              {legs.map((leg) => (
                <CssPressable
                  key={leg.id}
                  className="bp-leg"
                  data-active={leg.id === front.id ? '' : undefined}
                  onPress={() => toFront(leg.id)}
                >
                  <View className="bp-rail">
                    <View className="bp-dot" />
                    <View className="bp-rail-line" />
                  </View>
                  <View className="bp-leg-text">
                    <Text className="bp-leg-route">{`${leg.from.code} → ${leg.to.code}`}</Text>
                    <Text className="bp-leg-when">{`${leg.date} · ${leg.departs} – ${leg.arrives}`}</Text>
                  </View>
                  <BlockIcon name="chevron-right" size={18} color={mutedColor} />
                </CssPressable>
              ))}
            </View>
          </View>
        </View>
      </ScrollView>
    </View>
  );
}

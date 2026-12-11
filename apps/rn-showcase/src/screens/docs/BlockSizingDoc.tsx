import React, { useState } from 'react';
import { Text, View } from 'react-native';
import { DemoCard, DocLead, DocScreen, DocSection, PillButton, Tile } from '../../components/DocPrimitives';

export function BlockSizingDoc() {
  const [unwrap, setUnwrap] = useState(true);

  return (
    <DocScreen>
      <DocLead badge="Taffy Block & Math">
        CSS block flow with vertical margin collapse, display: contents, mixed-unit calc()/clamp(),
        intrinsic sizing keywords (min-content, max-content, fit-content), viewport units, and
        env(safe-area-inset-*).
      </DocLead>

      <DocSection
        title="Block Margin Collapse"
        description="Box A has margin-bottom: 24px and Box B has margin-top: 16px — in CSS block flow they collapse to 24px, not 40px."
      >
        <DemoCard>
          <View className="doc-block-wrap">
            <View className="doc-collapse-a">
              <Text className="text-xs font-semibold text-app-fg">Box A · mb: 24px</Text>
            </View>
            <View className="doc-collapse-b">
              <Text className="text-xs font-semibold text-app-fg">
                Box B · mt: 16px (collapsed gap = 24px)
              </Text>
            </View>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="display: contents"
        description="Toggle display: contents on the middle wrapper: its children join the parent horizontal row directly."
      >
        <DemoCard>
          <View className="flex flex-row gap-2">
            <PillButton
              label={unwrap ? 'display: contents' : 'display: flex (col)'}
              active={unwrap}
              onPress={() => setUnwrap((v) => !v)}
            />
          </View>
          <View className="flex flex-row items-center gap-2 rounded-xl bg-app-bg p-2.5">
            <Tile className="bg-sky-500">01</Tile>
            <View className={unwrap ? 'doc-contents' : 'flex flex-col gap-2 rounded-lg border border-dashed border-app-accent p-1.5'}>
              <Tile className="bg-emerald-500">02</Tile>
              <Tile className="bg-amber-500">03</Tile>
            </View>
            <Tile className="bg-pink-500">04</Tile>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="Mixed calc(), clamp() & Viewport Units"
        description="Stock Yoga rejects calc(100% - 48px) and clamp(); Taffy evaluates them per layout pass."
      >
        <DemoCard>
          <View className="flex flex-col gap-2">
            <View className="doc-calc-mix rounded-lg bg-indigo-500 px-3 py-2">
              <Text className="text-xs font-bold text-white">width: calc(100% - 48px)</Text>
            </View>
            <View className="doc-clamp-box rounded-lg bg-emerald-600 px-3 py-2">
              <Text className="text-xs font-bold text-white">width: clamp(140px, 62%, 260px)</Text>
            </View>
            <View className="doc-vw-box rounded-lg bg-rose-500 px-3 py-2">
              <Text className="text-xs font-bold text-white">width: 45vw</Text>
            </View>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="Intrinsic Keywords & Box Sizing"
        description="min-content, max-content, fit-content, plus border-box vs content-box."
      >
        <DemoCard>
          <View className="flex flex-col gap-2">
            <View className="doc-min-content rounded-lg bg-violet-500/20 px-2.5 py-1.5 border border-violet-500/40">
              <Text className="text-xs font-semibold text-app-fg">min-content wraps</Text>
            </View>
            <View className="doc-fit-content rounded-lg bg-cyan-500/20 px-2.5 py-1.5 border border-cyan-500/40">
              <Text className="text-xs font-semibold text-app-fg">fit-content hugs text</Text>
            </View>
            <View className="doc-max-content rounded-lg bg-amber-500/20 px-2.5 py-1.5 border border-amber-500/40">
              <Text className="text-xs font-semibold text-app-fg">max-content single line</Text>
            </View>
          </View>

          <View className="flex flex-col gap-2 pt-1">
            <View className="box-border w-[160px] rounded-lg border-4 border-app-accent bg-app-accent-soft p-3">
              <Text className="text-[11px] font-semibold text-app-fg">
                border-box: 160pt total
              </Text>
            </View>
            <View className="box-content w-[160px] rounded-lg border-4 border-pink-500 bg-pink-500/15 p-3">
              <Text className="text-[11px] font-semibold text-app-fg">
                content-box: 160 + pad + border
              </Text>
            </View>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="env(safe-area-inset-*)"
        description="Safe area insets synced into CSS env() for notches and home indicators."
      >
        <DemoCard>
          <View className="doc-safe-bar rounded-xl bg-app-accent-soft border border-app-accent/40">
            <Text className="text-xs font-semibold text-app-accent">
              Padded with max(10px, env(safe-area-inset-*))
            </Text>
          </View>
        </DemoCard>
      </DocSection>
    </DocScreen>
  );
}

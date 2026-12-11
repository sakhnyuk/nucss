import React, { useState } from 'react';
import { Text, View } from 'react-native';
import { DemoCard, DocLead, DocScreen, DocSection, PillButton, Tile } from '../../components/DocPrimitives';

export function GridDoc() {
  const [cols, setCols] = useState<2 | 3 | 4>(3);
  const [swapAreas, setSwapAreas] = useState(false);
  const [reorder, setReorder] = useState(false);

  const colsClass = cols === 2 ? 'grid-cols-2' : cols === 4 ? 'grid-cols-4' : 'grid-cols-3';

  return (
    <DocScreen>
      <DocLead badge="Taffy Layout Engine">
        CSS Grid lays children out in explicit tracks, fractional fr units, spans, named template
        areas, auto-fill minmax() columns, and CSS order — impossible in stock React Native Yoga.
      </DocLead>

      <DocSection
        title="Tracks & fr Units"
        description="Switch column count dynamically on the same CssView without unmounting."
      >
        <DemoCard>
          <View className="flex flex-row gap-2">
            {([2, 3, 4] as const).map((n) => (
              <PillButton
                key={n}
                label={`${n} cols`}
                active={cols === n}
                onPress={() => setCols(n)}
              />
            ))}
          </View>
          <View className={`grid ${colsClass} gap-2`}>
            {['01', '02', '03', '04', '05', '06'].map((label) => (
              <Tile key={label}>{label}</Tile>
            ))}
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="Spanning & Order"
        description="col-span-*, row-span-*, and CSS order rearrange tiles without changing JSX order."
      >
        <DemoCard>
          <View className="flex flex-row gap-2">
            <PillButton
              label={reorder ? 'order: active' : 'Toggle CSS order'}
              active={reorder}
              onPress={() => setReorder((v) => !v)}
            />
          </View>
          <View className="grid grid-cols-3 gap-2">
            <Tile className={`col-span-2 bg-indigo-500 ${reorder ? 'order-last' : ''}`}>
              col-span-2
            </Tile>
            <Tile className={`bg-pink-500 ${reorder ? 'order-first' : ''}`}>02</Tile>
            <Tile className="bg-sky-500">03</Tile>
            <Tile className="col-span-2 bg-emerald-500">04 (span 2)</Tile>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="repeat(auto-fill, minmax(76px, 1fr))"
        description="Fits as many 76pt tracks as the container allows, distributing leftover space equally."
      >
        <DemoCard>
          <View className="grid grid-cols-[repeat(auto-fill,minmax(76px,1fr))] gap-2">
            {['A', 'B', 'C', 'D', 'E', 'F', 'G'].map((t) => (
              <Tile key={t} className="bg-cyan-600">
                {t}
              </Tile>
            ))}
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="Named Template Areas (grid-template-areas)"
        description="Flip the sidebar from left to right purely via a CSS data-alt attribute rule."
      >
        <DemoCard>
          <View className="flex flex-row gap-2">
            <PillButton
              label={swapAreas ? 'Sidebar: Right' : 'Sidebar: Left'}
              active={swapAreas}
              onPress={() => setSwapAreas((v) => !v)}
            />
          </View>
          <View className="doc-grid-areas" data-alt={swapAreas ? 'true' : 'false'}>
            <View className="doc-area-head flex items-center justify-center rounded-lg bg-sky-500">
              <Text className="text-xs font-bold text-white">head</Text>
            </View>
            <View className="doc-area-side flex items-center justify-center rounded-lg bg-pink-500">
              <Text className="text-xs font-bold text-white">side</Text>
            </View>
            <View className="doc-area-main flex items-center justify-center rounded-lg bg-indigo-500">
              <Text className="text-xs font-bold text-white">main</Text>
            </View>
            <View className="doc-area-foot flex items-center justify-center rounded-lg bg-amber-500">
              <Text className="text-xs font-bold text-white">foot</Text>
            </View>
          </View>
        </DemoCard>
      </DocSection>
    </DocScreen>
  );
}

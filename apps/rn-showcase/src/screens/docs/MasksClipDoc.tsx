import React, { useState } from 'react';
import { Text, View } from 'react-native';
import { CssPressable } from '../../components/CssPressable';
import { DemoCard, DocLead, DocScreen, DocSection, PillButton } from '../../components/DocPrimitives';

type BlendKind = 'multiply' | 'screen' | 'overlay' | 'difference';

export function MasksClipDoc() {
  const [blend, setBlend] = useState<BlendKind>('multiply');
  const [parentTaps, setParentTaps] = useState(0);
  const [childTaps, setChildTaps] = useState(0);

  return (
    <DocScreen>
      <DocLead badge="Compositing & Hit-Testing">
        CSS mask-image with mask-composite: intersect, clip-path shapes (iOS), mix-blend-mode,
        filter chains, and CSS pointer-events: none with pointer-events: auto children.
      </DocLead>

      <DocSection
        title="mask-image & mask-composite: intersect"
        description="Gradient fade mask and dual radial notch cutout like the Boarding Pass ticket."
      >
        <DemoCard>
          <View className="doc-mask-fade flex h-16 justify-center rounded-xl px-4">
            <Text className="text-xs font-bold text-white">mask-image: linear-gradient fade</Text>
          </View>
          <View className="doc-mask-notches flex h-20 items-center justify-center px-6">
            <Text className="text-xs font-bold text-white text-center">
              Two radial masks + mask-composite: intersect
            </Text>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="clip-path (iOS)"
        description="Polygon parallelogram, circle, and rounded inset clipped natively on iOS."
      >
        <DemoCard>
          <View className="grid grid-cols-3 gap-2">
            <View className="doc-clip-poly flex h-16 items-center justify-center">
              <Text className="text-[11px] font-bold text-white">polygon</Text>
            </View>
            <View className="doc-clip-circle flex h-16 items-center justify-center">
              <Text className="text-[11px] font-bold text-white">circle</Text>
            </View>
            <View className="doc-clip-inset flex h-16 items-center justify-center">
              <Text className="text-[11px] font-bold text-white">inset</Text>
            </View>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection title="mix-blend-mode">
        <DemoCard>
          <View className="flex flex-row flex-wrap gap-1.5">
            {(['multiply', 'screen', 'overlay', 'difference'] as const).map((m) => (
              <PillButton key={m} label={m} active={blend === m} onPress={() => setBlend(m)} />
            ))}
          </View>
          <View className="doc-blend-stage">
            <View className={`doc-blend-pill doc-blend-${blend}`}>
              <Text className="text-xs font-bold text-white">{`mix-blend-mode: ${blend}`}</Text>
            </View>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection title="filter (drop-shadow & opacity)">
        <DemoCard>
          <View className="grid grid-cols-3 gap-2.5">
            <View className="doc-filter-drop flex h-16 items-center justify-center rounded-xl bg-indigo-500 px-2">
              <Text className="text-[11px] font-bold text-white text-center">drop-shadow()</Text>
            </View>
            <View className="doc-filter-opacity flex h-16 items-center justify-center rounded-xl bg-rose-500 px-2">
              <Text className="text-[11px] font-bold text-white text-center">opacity(0.55)</Text>
            </View>
            <View className="doc-filter-chain flex h-16 items-center justify-center rounded-xl bg-violet-600 px-2">
              <Text className="text-[11px] font-bold text-white text-center">chained</Text>
            </View>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="pointer-events: none + child pointer-events: auto"
        description="Tapping the dashed area passes through (parent taps stay 0); tapping the inner button increments child taps."
      >
        <DemoCard>
          <CssPressable
            className="doc-pe-parent"
            accessible={false}
            onPress={() => setParentTaps((n) => n + 1)}
          >
            <Text className="mb-2 text-xs text-app-muted">
              {`Parent hits: ${parentTaps} · Child hits: ${childTaps}`}
            </Text>
            <CssPressable
              className="doc-pe-child active:scale-95"
              onPress={() => setChildTaps((n) => n + 1)}
            >
              <Text className="text-xs font-bold text-white">Tap child (pointer-events: auto)</Text>
            </CssPressable>
          </CssPressable>
        </DemoCard>
      </DocSection>
    </DocScreen>
  );
}

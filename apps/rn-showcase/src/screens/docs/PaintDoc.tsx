import React from 'react';
import { Text, View } from 'react-native';
import { DemoCard, DocLead, DocScreen, DocSection } from '../../components/DocPrimitives';

export function PaintDoc() {
  return (
    <DocScreen>
      <DocLead badge="Native CssPaint">
        Multi-layer gradients (linear, radial, conic, repeating-*), inset and multi-layer box
        shadows, outlines with offset, per-side border styles, percentage & elliptical radii, and
        corner-shape — all drawn natively on iOS CoreGraphics and Android Canvas.
      </DocLead>

      <DocSection title="Gradients & Multi-Layer Backgrounds">
        <DemoCard>
          <View className="grid grid-cols-2 gap-2.5">
            <View className="doc-grad-linear flex h-20 flex-col justify-end rounded-2xl p-2.5">
              <Text className="text-xs font-bold text-white">linear (oklch)</Text>
            </View>
            <View className="doc-grad-radial flex h-20 flex-col justify-end rounded-2xl p-2.5">
              <Text className="text-xs font-bold text-white">radial</Text>
            </View>
            <View className="doc-grad-conic flex h-20 items-center justify-center rounded-2xl">
              <Text className="text-xs font-bold text-white">conic</Text>
            </View>
            <View className="doc-grad-multi flex h-20 flex-col justify-end rounded-2xl p-2.5">
              <Text className="text-xs font-bold text-white">3-layer stack</Text>
            </View>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="Repeating Gradients & Thin Periods"
        description="Hard stops repeat crisply: stripes, concentric rings, rays, 120-tick dial, and crossed graph paper."
      >
        <DemoCard>
          <View className="grid grid-cols-3 gap-2">
            <View className="doc-rep-stripes flex h-20 items-center justify-center rounded-xl">
              <Text className="rounded bg-black/45 px-1.5 py-0.5 text-[10px] font-bold text-white">
                stripes
              </Text>
            </View>
            <View className="doc-rep-rings flex h-20 items-center justify-center rounded-xl">
              <Text className="rounded bg-black/45 px-1.5 py-0.5 text-[10px] font-bold text-white">
                rings
              </Text>
            </View>
            <View className="doc-rep-rays flex h-20 items-center justify-center rounded-xl">
              <Text className="rounded bg-black/45 px-1.5 py-0.5 text-[10px] font-bold text-white">
                rays
              </Text>
            </View>
          </View>
          <View className="grid grid-cols-2 gap-2">
            <View className="doc-rep-dial flex h-24 items-center justify-center rounded-full border border-app-border">
              <Text className="rounded bg-app-surface/90 px-2 py-0.5 text-[11px] font-bold text-app-fg">
                120 ticks (0.5°)
              </Text>
            </View>
            <View className="doc-rep-graph flex h-24 items-center justify-center rounded-xl border border-app-border">
              <Text className="rounded bg-app-surface/90 px-2 py-0.5 text-[11px] font-bold text-app-fg">
                graph paper
              </Text>
            </View>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection title="Inset + Multi Box Shadow & Outline Offset">
        <DemoCard>
          <View className="doc-shadow-multi flex h-20 items-center justify-center rounded-2xl p-3">
            <Text className="text-xs font-bold text-app-fg">
              2 outer shadows + 1 inset shadow
            </Text>
          </View>
          <View className="doc-outline-demo flex h-14 items-center justify-center">
            <Text className="text-xs font-bold text-app-accent">
              outline: 3px dashed · outline-offset: 4px
            </Text>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection title="Per-Side Borders, Elliptical Radii & corner-shape">
        <DemoCard>
          <View className="doc-border-sides flex h-14 items-center justify-center rounded-lg">
            <Text className="text-xs font-semibold text-app-fg">
              solid · dashed · dotted · double
            </Text>
          </View>
          <View className="flex flex-row items-center gap-3">
            <View className="doc-radius-elliptical flex h-16 flex-1 items-center justify-center">
              <Text className="text-xs font-bold text-white">elliptical /</Text>
            </View>
            <View className="doc-radius-pct flex size-16 items-center justify-center">
              <Text className="text-xs font-bold text-white">50%</Text>
            </View>
          </View>
          <View className="grid grid-cols-2 gap-2.5">
            {(
              [
                ['doc-corner-round', 'corner-shape: round'],
                ['doc-corner-squircle', 'corner-shape: squircle'],
              ] as const
            ).map(([cls, label]) => (
              <View
                key={label}
                className={`${cls} flex h-16 items-center justify-center bg-indigo-500`}
              >
                <Text className="text-xs font-bold text-white">{label}</Text>
              </View>
            ))}
          </View>
        </DemoCard>
      </DocSection>
    </DocScreen>
  );
}

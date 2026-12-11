import React, { useState } from 'react';
import { Text, View } from 'react-native';
import { DemoCard, DocLead, DocScreen, DocSection, PillButton } from '../../components/DocPrimitives';

export function ContainerDoc() {
  const [size, setSize] = useState<'narrow' | 'medium' | 'wide'>('wide');
  const [accentTone, setAccentTone] = useState(false);

  const widthStyle =
    size === 'narrow' ? { width: 185 } : size === 'medium' ? { width: 265 } : { width: '100%' as const };

  return (
    <DocScreen>
      <DocLead badge="Container Queries">
        @container size queries, named & nested containers, style(--var: value) queries, and
        container-relative units (cqw / cqh) evaluated natively inside Rust Taffy islands.
      </DocLead>

      <DocSection
        title="Named Size Container & cqw Unit"
        description="Grid jumps from 1 → 2 → 3 columns as the container crosses 230px and 310px, while the meter tracks 48cqw."
      >
        <DemoCard>
          <View className="flex flex-row gap-2">
            <PillButton label="185px" active={size === 'narrow'} onPress={() => setSize('narrow')} />
            <PillButton label="265px" active={size === 'medium'} onPress={() => setSize('medium')} />
            <PillButton label="100%" active={size === 'wide'} onPress={() => setSize('wide')} />
          </View>

          <View className="doc-cq-host" style={widthStyle}>
            <View className="flex flex-col gap-2.5">
              <View className="doc-cq-meter">
                <Text className="text-[11px] font-bold text-white">width: 48cqw</Text>
              </View>
              <View className="doc-cq-grid">
                {['Alpha', 'Beta', 'Gamma'].map((label) => (
                  <View
                    key={label}
                    className="flex h-11 items-center justify-center rounded-lg border border-app-border bg-app-surface"
                  >
                    <Text className="text-xs font-semibold text-app-fg">{label}</Text>
                  </View>
                ))}
              </View>
            </View>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="Nested Named Containers"
        description="inner-box is 68% of outer-box. The pill queries inner-box (min-width: 170px) and turns emerald when wide enough."
      >
        <DemoCard>
          <View className="doc-cq-outer" style={widthStyle}>
            <Text className="text-xs font-semibold text-app-muted">outer-box</Text>
            <View className="doc-cq-inner">
              <View className="doc-cq-pill">
                <Text className="text-xs font-bold text-app-fg">
                  @container inner-box (≥170px)
                </Text>
              </View>
            </View>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="Style Queries (@container style(--doc-tone: accent))"
        description="Queries a custom property on an ancestor container without touching child className."
      >
        <DemoCard>
          <View className="flex flex-row gap-2">
            <PillButton
              label={accentTone ? '--doc-tone: accent' : '--doc-tone: neutral'}
              active={accentTone}
              onPress={() => setAccentTone((v) => !v)}
            />
          </View>
          <View className="doc-cq-style-host" data-tone={accentTone ? 'accent' : 'neutral'}>
            <View className="doc-cq-style-card">
              <Text className="text-xs font-bold text-app-fg">
                Child matched by @container styled-box style(--doc-tone: accent)
              </Text>
            </View>
          </View>
        </DemoCard>
      </DocSection>
    </DocScreen>
  );
}

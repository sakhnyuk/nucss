import React, { useState } from 'react';
import { Text, View } from 'react-native';
import { CssPressable } from '../../components/CssPressable';
import { DemoCard, DocLead, DocScreen, DocSection, PillButton } from '../../components/DocPrimitives';

export function TransformsDoc() {
  const [flipped, setFlipped] = useState(false);

  return (
    <DocScreen>
      <DocLead badge="2D & 3D Transforms">
        Individual transform properties (translate, rotate, scale), custom transform-origin, and 3D
        perspective rotations via native CATransform3D / RotationY.
      </DocLead>

      <DocSection
        title="Individual Transform Properties"
        description="CSS Transforms Level 2: translate, rotate, and scale compose independently."
      >
        <DemoCard>
          <View className="flex flex-row items-center justify-around py-4">
            <View className="doc-tf-translate flex size-16 items-center justify-center rounded-xl bg-sky-500">
              <Text className="text-[11px] font-bold text-white">translate</Text>
            </View>
            <View className="doc-tf-rotate flex size-16 items-center justify-center rounded-xl bg-violet-500">
              <Text className="text-[11px] font-bold text-white">rotate</Text>
            </View>
            <View className="doc-tf-scale flex size-16 items-center justify-center rounded-xl bg-emerald-500">
              <Text className="text-[11px] font-bold text-white">scale</Text>
            </View>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="transform-origin"
        description="Same 18deg rotation anchored at top-left (0% 0%), center (50% 50%), and bottom-right (100% 100%)."
      >
        <DemoCard>
          <View className="flex flex-row items-center justify-around py-5">
            <View className="rounded-xl border border-dashed border-app-border">
              <View className="doc-tf-origin-tl flex size-16 items-center justify-center rounded-xl bg-amber-500">
                <Text className="text-[10px] font-bold text-white">0% 0%</Text>
              </View>
            </View>
            <View className="rounded-xl border border-dashed border-app-border">
              <View className="doc-tf-origin-c flex size-16 items-center justify-center rounded-xl bg-indigo-500">
                <Text className="text-[10px] font-bold text-white">50% 50%</Text>
              </View>
            </View>
            <View className="rounded-xl border border-dashed border-app-border">
              <View className="doc-tf-origin-br flex size-16 items-center justify-center rounded-xl bg-rose-500">
                <Text className="text-[10px] font-bold text-white">100% 100%</Text>
              </View>
            </View>
          </View>
        </DemoCard>
      </DocSection>

      <DocSection
        title="3D Perspective Card Flip"
        description="Tap the card or button to flip between front and back faces in 3D perspective space."
      >
        <DemoCard>
          <View className="flex flex-row gap-2">
            <PillButton
              label={flipped ? 'Show Front' : 'Flip Card 180°'}
              active={flipped}
              onPress={() => setFlipped((v) => !v)}
            />
          </View>
          <CssPressable
            className="doc-flip-scene"
            data-flipped={flipped ? 'true' : 'false'}
            onPress={() => setFlipped((v) => !v)}
          >
            <View className="doc-flip-face doc-flip-front">
              <Text className="text-[11px] font-bold tracking-wider text-white/80 uppercase">
                Front face · rotateY(0deg)
              </Text>
              <Text className="text-lg font-bold text-white">Tap to flip in 3D</Text>
            </View>
            <View className="doc-flip-face doc-flip-back">
              <Text className="text-[11px] font-bold tracking-wider text-white/80 uppercase">
                Back face · perspective(700px) rotateY(360deg)
              </Text>
              <Text className="text-lg font-bold text-white">Native CATransform3D / RotationY</Text>
            </View>
          </CssPressable>
        </DemoCard>
      </DocSection>
    </DocScreen>
  );
}

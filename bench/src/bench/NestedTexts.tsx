// The cards bench with nested texts (docs/TEXT.md): the classes variant's list (gallery/BenchCss.tsx), each card's
// subtitle with a bold part and a link written as nested `Text`s, so every subtitle is a label with two runs. Run
// alone (`--only nested`): what a paragraph with nested texts costs beside the same card without them
// (`--only classes`).
import { Text, View } from '@nucss/nitro-ui'
import type { ListProps, Variant } from './BenchScreen'
import './nested.css'

function NestedList({ n, wide, bump, allPad }: ListProps) {
  return (
    <View className={`bn-list${wide ? ' wide' : ''}${allPad ? ' padded' : ''}`}>
      {Array.from({ length: n }, (_, i) => (
        <View key={i} className={bump && i === 0 ? 'bn-card bump' : 'bn-card'}>
          <View className="bn-avatar" />
          <View className="bn-col">
            <Text className="bn-title">{`Card title number ${i}`}</Text>
            <Text className="bn-sub">
              A subtitle with <Text className="bn-strong">a few</Text> more <Text className="bn-link">words</Text> to wrap {i}
            </Text>
          </View>
          {i % 3 === 0 ? <View className="bn-badge" /> : null}
        </View>
      ))}
    </View>
  )
}

export const nestedVariant: Variant = { name: 'nested texts', List: NestedList }

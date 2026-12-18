// The CSS variant of the on-device layout benchmark (bench/BenchScreen.tsx): the same list with nucss's
// classes (css/12-bench.css). Its "all cards padding" is one class on the list that changes a custom property.
import { Text, View } from '@nucss/nitro-ui'
import type { ListProps, Variant } from '../bench/BenchScreen'

function CssList({ n, wide, bump, allPad }: ListProps) {
  return (
    <View className={`bn-list${wide ? ' wide' : ''}${allPad ? ' padded' : ''}`}>
      {Array.from({ length: n }, (_, i) => (
        <View key={i} className={bump && i === 0 ? 'bn-card bump' : 'bn-card'}>
          <View className="bn-avatar" />
          <View className="bn-col">
            <Text className="bn-title">{`Card title number ${i}`}</Text>
            <Text className="bn-sub">{`A subtitle with a few more words to wrap ${i}`}</Text>
          </View>
          {i % 3 === 0 ? <View className="bn-badge" /> : null}
        </View>
      ))}
    </View>
  )
}

export const cssVariant: Variant = { name: 'nucss classes', List: CssList }

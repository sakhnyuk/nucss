// Page 11: a real screen from classes only (css/11-screen.css): scroll views with className, images sized and fitted
// by CSS, text that wraps and clamps. No style prop, no text props.
import { Image, ScrollView, Text, View } from '@nucss/nitro-ui'
import { useState } from 'react'
import landscape from '../../assets/images/landscape.jpg'
import portrait from '../../assets/images/portrait.jpeg'
import { Tap } from '../ui'

const chips = ['For you', 'Following', 'Design', 'Engineering', 'Travel', 'Photography', 'Music', 'Food']
const cards = ['Mountains at dawn', 'A long walk on the coast', 'City lights', 'Quiet forest', 'Desert road']
const fits = ['fill', 'contain', 'cover', 'none', 'scale-down'] as const

export function ScreenPage() {
  const [chip, setChip] = useState(0)
  return (
    <View className="sc-page">
      <View className="sc-header">
        <Image className="sc-avatar" image={portrait} />
        <View className="sc-who">
          <Text className="sc-name">Ada Lovelace</Text>
          <Text className="sc-sub">Notes on the Analytical Engine · 2 h</Text>
        </View>
      </View>

      <ScrollView className="sc-chips" showsHorizontalScrollIndicator={false}>
        {chips.map((c, i) => (
          <Tap key={c} className={i === chip ? 'sc-chip on' : 'sc-chip'} onTap={() => setChip(i)}>
            <Text>{c}</Text>
          </Tap>
        ))}
      </ScrollView>

      <View className="sc-hero">
        <Image className="sc-hero-img" image={landscape} />
        <View className="sc-hero-body">
          <Text className="sc-title">
            A picture fitted by object-fit: cover, at 16:9 from aspect-ratio, and a title long enough to wrap onto a
            second line and be clamped there by line-clamp: 2
          </Text>
          <View className="sc-meta">
            <View className="sc-dot" />
            <Text className="sc-sub">Live · 1,204 watching</Text>
          </View>
        </View>
      </View>

      <Text className="sc-name sc-pad">More like this</Text>
      <ScrollView className="sc-rail" showsHorizontalScrollIndicator={false}>
        {cards.map((c, i) => (
          <View key={c} className="sc-card">
            <Image className="sc-card-img" image={i % 2 === 0 ? landscape : portrait} />
            <Text className="sc-card-title">{c}</Text>
            <Text className="sc-sub">{`${3 + i} min read`}</Text>
          </View>
        ))}
      </ScrollView>

      <Text className="sc-name sc-pad">Gallery</Text>
      <View className="sc-grid">
        {Array.from({ length: 9 }, (_, i) => (
          <Image key={String(i)} className="sc-thumb" image={i % 3 === 1 ? portrait : landscape} />
        ))}
      </View>

      <Text className="sc-name sc-pad">object-fit</Text>
      <View className="sc-fits">
        {fits.map((f) => (
          <View key={f} className="sc-fit">
            <Image className={`sc-fit-img sc-fit-${f}`} image={portrait} />
            <Text className="sc-caption">{f}</Text>
          </View>
        ))}
      </View>
    </View>
  )
}

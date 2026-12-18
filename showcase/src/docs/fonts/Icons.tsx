import { Text, View } from '@nucss/nitro-ui'
import './fonts.css'

export function Icons() {
  return (
    // #region example
    <View className="flex flex-col gap-3">
      <View className="flex flex-row items-center gap-4">
        <Text className="shapes text-3xl text-sky-500">{''}</Text>
        <Text className="shapes text-3xl text-emerald-500">{''}</Text>
        <Text className="shapes text-3xl text-amber-500">{''}</Text>
        <Text className="shapes text-3xl text-rose-500">{''}</Text>
      </View>
      <Text className="inter-with-shapes text-lg">{'Press  to play,  to pause'}</Text>
    </View>
    // #endregion
  )
}

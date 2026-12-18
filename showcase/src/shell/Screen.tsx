// A screen of the app: the page scrolls under the native navigation bar, starting below it as NitroUI's own screens
// do (the screen's safe area includes the bar). `min-h-0` as on the web: a flex item's automatic minimum height is its
// content, which would make the screen as tall as its page and leave the scroll view nothing to scroll (Yoga has no
// such minimum, so React Native code doesn't write it).
import { useSafeAreaInsets } from 'nitro-ui-renderer'
import { ScrollView, View } from '@nucss/nitro-ui'
import type { ReactNode } from 'react'

export function Screen({ children }: { children: ReactNode }) {
  const insets = useSafeAreaInsets()
  return (
    <View className="flex min-h-0 flex-1 flex-col bg-background" layout={{ paddingTop: insets.top }}>
      <ScrollView className="min-h-0 flex-1">
        <View className="flex flex-col gap-8 px-4 pt-4 pb-24 md:mx-auto md:w-full md:max-w-[720px] md:px-6">{children}</View>
      </ScrollView>
    </View>
  )
}

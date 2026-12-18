import { Text, View } from '@nucss/nitro-ui'
import { Button } from '../../kit/button'
import { useTheme } from '../../theme/ThemeProvider'

export function AppScheme() {
  const theme = useTheme()
  return (
    <View className="flex flex-col gap-3">
      <Text className="text-subheadline text-foreground">{`The app is ${theme.resolved}; the setting is "${theme.scheme}".`}</Text>
      <Button onPress={() => theme.setScheme(theme.resolved === 'dark' ? 'light' : 'dark')}>Switch the whole app</Button>
    </View>
  )
}

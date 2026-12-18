import { useNavigation } from 'nitro-ui-navigation'
import { Text, View } from '@nucss/nitro-ui'
import { Button } from '../../kit/button'
import { Screen } from '../../shell/Screen'

export function NativeSheetButton() {
  const navigation = useNavigation<{ push(name: string): void }>()
  return (
    <Button variant="secondary" className="self-start" onPress={() => navigation.push('native-sheet')}>
      Open the native sheet
    </Button>
  )
}

/** The screen the native stack presents as a sheet: ordinary CSS inside a platform sheet. */
export function NativeSheetScreen() {
  return (
    <Screen>
      <View className="flex flex-col gap-3">
        <Text className="text-title3 font-semibold text-foreground">A native sheet</Text>
        <Text className="text-body text-muted-foreground">Drag it down to close. Its content is laid out and painted by nucss like any screen.</Text>
      </View>
    </Screen>
  )
}

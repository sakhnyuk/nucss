import { Text, View } from '@nucss/nitro-ui'
import { Button } from '../../kit/button'
import { Icon } from '../../kit/icon'

export function WithIcon() {
  return (
    // #region example
    <View className="flex flex-row flex-wrap items-center gap-2">
      <Button variant="outline">
        <Icon name="mail" />
        <Text>Login with Email</Text>
      </Button>
      <Button size="icon" variant="secondary">
        <Icon name="plus" />
      </Button>
    </View>
    // #endregion
  )
}

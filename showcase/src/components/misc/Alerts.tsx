import { View } from '@nucss/nitro-ui'
import { Alert, AlertDescription, AlertTitle } from '../../kit/alert'
import { Icon } from '../../kit/icon'

export function Alerts() {
  return (
    // #region example
    <View className="flex flex-col gap-4">
      <Alert>
        <Icon name="circle-check" />
        <AlertTitle>Success! Your changes have been saved</AlertTitle>
        <AlertDescription>This is an alert with icon, title and description.</AlertDescription>
      </Alert>
      <Alert variant="destructive">
        <Icon name="circle-alert" />
        <AlertTitle>Unable to process your payment.</AlertTitle>
        <AlertDescription>Please verify your billing information and try again.</AlertDescription>
      </Alert>
      <Alert>
        <AlertTitle>Without an icon</AlertTitle>
        <AlertDescription>{'No icon: the first column is 0 wide.'}</AlertDescription>
      </Alert>
    </View>
    // #endregion
  )
}

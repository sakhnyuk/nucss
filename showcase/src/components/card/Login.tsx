import { Text, View } from '@nucss/nitro-ui'
import { Button } from '../../kit/button'
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from '../../kit/card'
import { Input } from '../../kit/input'
import { Label } from '../../kit/label'

export function Login() {
  return (
    // #region example
    <Card>
      <CardHeader>
        <CardTitle>Login to your account</CardTitle>
        <CardDescription>Enter your email below to login to your account</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-4">
        <View className="flex flex-col gap-2">
          <Label>Email</Label>
          <Input placeholder="m@example.com" />
        </View>
        <View className="flex flex-col gap-2">
          <Label>Password</Label>
          <Input />
        </View>
      </CardContent>
      <CardFooter className="flex-col gap-2">
        <Button className="w-full">Login</Button>
        <Button variant="outline" className="w-full">Login with Google</Button>
        <Text className="text-sm text-muted-foreground">Don't have an account? Sign up</Text>
      </CardFooter>
    </Card>
    // #endregion
  )
}

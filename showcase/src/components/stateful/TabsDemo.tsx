import { Button } from '../../kit/button'
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from '../../kit/card'
import { Input } from '../../kit/input'
import { Label } from '../../kit/label'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '../../kit/tabs'

export function TabsDemo() {
  return (
    // #region example
    <Tabs defaultValue="account">
      <TabsList>
        <TabsTrigger value="account">Account</TabsTrigger>
        <TabsTrigger value="password">Password</TabsTrigger>
      </TabsList>
      <TabsContent value="account">
        <Card>
          <CardHeader>
            <CardTitle>Account</CardTitle>
            <CardDescription>Make changes to your account here.</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-2">
            <Label>Name</Label>
            <Input defaultValue="Pedro Duarte" />
          </CardContent>
          <CardFooter>
            <Button>Save changes</Button>
          </CardFooter>
        </Card>
      </TabsContent>
      <TabsContent value="password">
        <Card>
          <CardHeader>
            <CardTitle>Password</CardTitle>
            <CardDescription>Change your password here.</CardDescription>
          </CardHeader>
          <CardFooter>
            <Button>Save password</Button>
          </CardFooter>
        </Card>
      </TabsContent>
    </Tabs>
    // #endregion
  )
}

// A block's screen: the block itself, or its source (shadcn's Preview / Code switch).
import type { ComponentType } from 'react'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '../kit/tabs'
import { Code } from '../shell/doc'
import { Screen } from '../shell/Screen'

export function blockScreen(Block: ComponentType, source: string): ComponentType {
  return function BlockScreen() {
    return (
      <Screen>
        <Tabs defaultValue="preview" className="gap-4">
          <TabsList>
            <TabsTrigger value="preview">Preview</TabsTrigger>
            <TabsTrigger value="code">Code</TabsTrigger>
          </TabsList>
          <TabsContent value="preview">
            <Block />
          </TabsContent>
          <TabsContent value="code">
            <Code>{source}</Code>
          </TabsContent>
        </Tabs>
      </Screen>
    )
  }
}

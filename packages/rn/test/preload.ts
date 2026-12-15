// Lightweight `react-native` stub for monorepo `bun test` runs (not included in published files).
import { mock } from 'bun:test'

const MockRnView = function View(): null {
  return null
}
MockRnView.displayName = 'View'

const MockRnText = function Text(): null {
  return null
}
MockRnText.displayName = 'Text'

const g = globalThis as { __nucTestCodegenCalls?: Array<{ name: string; options: unknown }> }
g.__nucTestCodegenCalls = []

mock.module('react-native', () => ({
  TurboModuleRegistry: {
    get: () => null,
  },
  codegenNativeComponent: (name: string, options?: unknown) => {
    g.__nucTestCodegenCalls?.push({ name, options })
    return name
  },
  View: MockRnView,
  Text: MockRnText,
  TouchableOpacity: () => null,
  TouchableHighlight: () => null,
  Modal: () => null,
}))

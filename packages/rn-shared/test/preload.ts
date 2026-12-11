// Lightweight `react-native` stub for monorepo `bun test` runs (not included in published files).
import { mock } from 'bun:test'

mock.module('react-native', () => ({
  TurboModuleRegistry: {
    get: () => null,
  },
}))

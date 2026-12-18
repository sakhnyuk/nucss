import type { TurboModule } from 'react-native'
import { TurboModuleRegistry } from 'react-native'

export interface Spec extends TurboModule {
  install(): boolean
  registerFont(data: string, family: string, embedded: string, alias: string, style: number): string
}

export default TurboModuleRegistry.get<Spec>('NucRnLite')

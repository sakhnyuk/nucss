import assert from 'node:assert/strict'
import { join } from 'node:path'
import templates from '../rn-compat/versions.json'
import type { Profile } from '../rn-compat/verify'
import { platforms, targets, type Platform, type RN } from './io'

export const releases = {
  '58': { expo: '58.1.2', 'expo-system-ui': '58.0.7', react: '19.3.0', 'react-dom': '19.3.0', 'react-native': '0.88.2' },
  '59': {
    expo: '59.0.5', 'expo-system-ui': '59.0.0', react: '19.3.0', 'react-dom': '19.3.0', 'react-native': '0.89.1',
    'expo-router': '59.0.5', 'expo-constants': '59.0.1', 'expo-linking': '59.0.1',
    'react-native-safe-area-context': '5.11.1', 'react-native-screens': '4.31.0',
  },
} as const

export type Selection = {
  rn: RN
  manager: 'cocoapods' | 'swiftpm'
  sdk?: keyof typeof releases
  upgradeFrom?: '58'
}

export function select(kind: 'expo' | 'bare', args: Record<string, string | undefined>): Selection {
  const sdk = kind === 'expo' ? args.sdk ?? '58' : undefined
  assert(sdk === undefined || sdk === '58' || sdk === '59', 'expected Expo SDK 58 or 59')
  const from = args['upgrade-from']
  if (from !== undefined) {
    assert(sdk === '59' && from === '58' && args['ios-manager'] === undefined, 'upgrade from SDK 58 without an explicit manager')
    return { sdk, rn: releases[sdk]['react-native'], manager: 'cocoapods', upgradeFrom: from }
  }
  const rn = sdk ? releases[sdk]['react-native'] : (args.rn ?? '0.88.2') as RN
  assert(Object.hasOwn(templates, rn), 'unsupported React Native version')
  const manager = args['ios-manager'] ?? (sdk === '59' ? 'swiftpm' : 'cocoapods')
  assert(manager === 'cocoapods' || (manager === 'swiftpm' && rn === '0.89.1'), 'unsupported iOS manager for this RN version')
  return { rn, manager, ...(sdk && { sdk }) }
}

export function managerSetting({ sdk, upgradeFrom, manager }: Selection) {
  return sdk === '59' && !upgradeFrom ? { useCocoaPods: manager === 'cocoapods' } : {}
}

export function supportsAndroid({ sdk, manager, upgradeFrom }: Selection) {
  return sdk === '59' ? manager === 'swiftpm' || !!upgradeFrom : manager === 'cocoapods'
}

export function cells(out: string) {
  const result: (Selection & { profile: Profile, platform: Platform, kind: 'bare' | 'expo', work: string })[] = []
  function add(kind: 'bare' | 'expo', path: string, options: Selection) {
    for (const profile of targets) for (const platform of platforms) {
      if (platform === 'android' && !supportsAndroid(options)) continue
      result.push({ ...options, profile, platform, kind, work: join(out, path, profile) })
    }
  }
  for (const rn of Object.keys(templates)) add('bare', 'bare/' + rn, select('bare', { rn }))
  add('bare', 'bare/0.89.1/swiftpm', select('bare', { rn: '0.89.1', 'ios-manager': 'swiftpm' }))
  add('expo', 'expo', select('expo', {}))
  for (const manager of ['swiftpm', 'cocoapods']) {
    add('expo', 'expo/59/' + manager, select('expo', { sdk: '59', 'ios-manager': manager }))
  }
  add('expo', 'expo/59/upgrade', select('expo', { sdk: '59', 'upgrade-from': '58' }))
  return result
}

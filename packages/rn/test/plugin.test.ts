import { afterEach, describe, expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import withNucssRn, {
  DEFAULT_ANDROID_MIN_SDK_VERSION,
  DEFAULT_IOS_DEPLOYMENT_TARGET,
  validateNucssRnConfig,
  validateNucssRnOptions,
} from '../app.plugin.js'
import { sixtyFourBitArchitectures } from '../plugin/withNucssRn.js'

const packageRoot = resolve(import.meta.dir, '..')
const sharedRoot = resolve(packageRoot, '../rn-shared')
const tempDirs: string[] = []

afterEach(() => {
  for (const dir of tempDirs.splice(0)) {
    rmSync(dir, { recursive: true, force: true })
  }
})

describe('@nucss/rn Expo Config Plugin', () => {
  test('requires iOS 16.0 and Android SDK 24 by default', () => {
    expect(DEFAULT_IOS_DEPLOYMENT_TARGET).toBe('16.0')
    expect(DEFAULT_ANDROID_MIN_SDK_VERSION).toBe(24)
    expect(validateNucssRnOptions()).toEqual({
      tailwind: undefined,
      cssInput: undefined,
      iosDeploymentTarget: '16.0',
      androidMinSdkVersion: 24,
      silent: false,
      warn: undefined,
    })

    const warnings15: string[] = []
    validateNucssRnConfig(
      { name: 'demo', ios: { deploymentTarget: '15.1' }, android: { minSdkVersion: 24 } },
      { warn: (m) => warnings15.push(m) },
    )
    expect(warnings15.length).toBe(1)
    expect(warnings15[0]).toContain('16.0')

    const warnings16: string[] = []
    validateNucssRnConfig(
      { name: 'demo', ios: { deploymentTarget: '16.0' }, android: { minSdkVersion: 24 } },
      { warn: (m) => warnings16.push(m) },
    )
    expect(warnings16).toEqual([])

    // Passing a plugin option iosDeploymentTarget below 16.0 warns explicitly.
    const optionWarnings: string[] = []
    validateNucssRnConfig(
      { name: 'demo', ios: { deploymentTarget: '16.0' }, android: { minSdkVersion: 24 } },
      { iosDeploymentTarget: '15.1', warn: (m) => optionWarnings.push(m) },
    )
    expect(optionWarnings.length).toBe(1)
    expect(optionWarnings[0]).toContain('15.1')
    expect(optionWarnings[0]).toContain('16.0')
  })

  test('rejects newArchEnabled: false and restricts Android ABIs to 64-bit', () => {
    expect(() => withNucssRn({ name: 'a', newArchEnabled: false })).toThrow(/React Native >=0\.86\.3 <0\.90\.0.*New Architecture/)
    expect(() => withNucssRn({ name: 'a', ios: { newArchEnabled: false } })).toThrow(/New Architecture/)
    expect(() => withNucssRn({ name: 'a', android: { newArchEnabled: false } })).toThrow(/New Architecture/)

    const res = sixtyFourBitArchitectures([
      { type: 'property', key: 'reactNativeArchitectures', value: 'armeabi-v7a,arm64-v8a,x86,x86_64' },
    ])
    expect(res.kept).toEqual(['arm64-v8a', 'x86_64'])
    expect(res.dropped).toEqual(['armeabi-v7a', 'x86'])
  })

  test('stock Node.js loads app.plugin.js via require() and import() from physical node_modules/', () => {
    const projectDir = mkdtempSync(join(tmpdir(), 'nucss-rn-plugin-nm-'))
    tempDirs.push(projectDir)

    const sharedDst = join(projectDir, 'node_modules/@nucss/rn-shared')
    mkdirSync(join(sharedDst, 'plugin'), { recursive: true })
    cpSync(resolve(sharedRoot, 'package.json'), join(sharedDst, 'package.json'))
    cpSync(resolve(sharedRoot, 'plugin/createExpoPlugin.js'), join(sharedDst, 'plugin/createExpoPlugin.js'))

    const pkgDst = join(projectDir, 'node_modules/@nucss/rn')
    mkdirSync(join(pkgDst, 'plugin'), { recursive: true })
    cpSync(resolve(packageRoot, 'app.plugin.js'), join(pkgDst, 'app.plugin.js'))
    cpSync(resolve(packageRoot, 'plugin/withNucssRn.js'), join(pkgDst, 'plugin/withNucssRn.js'))
    writeFileSync(
      join(pkgDst, 'package.json'),
      JSON.stringify({
        name: '@nucss/rn',
        version: '0.2.0',
        type: 'module',
        exports: {
          './app.plugin.js': './app.plugin.js',
          './plugin': './app.plugin.js',
        },
      }),
    )

    const script = `
      const plugin = require('@nucss/rn/app.plugin.js');
      const viaPlugin = require('@nucss/rn/plugin');
      if (typeof plugin !== 'function' || plugin !== viaPlugin) throw new Error('unexpected export');
      const out = plugin({ name: 'demo', slug: 'demo' }, { silent: true });
      import('@nucss/rn/app.plugin.js').then((esm) => {
        console.log(JSON.stringify({ ok: out.name === 'demo', ios: esm.DEFAULT_IOS_DEPLOYMENT_TARGET }));
      });
    `
    const run = spawnSync('node', ['-e', script], { cwd: projectDir, encoding: 'utf8' })
    expect(run.status, run.stderr).toBe(0)
    expect(JSON.parse(run.stdout.trim())).toEqual({ ok: true, ios: '16.0' })
  })
})

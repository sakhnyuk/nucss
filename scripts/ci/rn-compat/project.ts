import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { chmodSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import templates from './versions.json'
import { prepareScenes } from './ios'
import { integrity, json, profiles, read, type Profile } from './verify'

const here = import.meta.dir
export const write = (file: string, data: unknown) => writeFileSync(file, JSON.stringify(data, null, 2) + '\n')

export function project(work: string, rn: keyof typeof templates, profile: Profile, tailwind: boolean) {
  const app = join(work, 'app')
  const template = join(work, 'template.tgz')
  const url = 'https://registry.npmjs.org/@react-native-community/template/-/template-' + rn + '.tgz'
  execFileSync('curl', ['-fsSL', '--retry', '2', url, '-o', template])
  assert.equal(integrity(readFileSync(template)), templates[rn], 'unexpected template tarball')
  mkdirSync(app)
  execFileSync('tar', ['-xzf', template, '-C', app, '--strip-components=2', 'package/template'])
  const pkg = json(join(app, 'package.json'))
  assert.equal(pkg.dependencies['react-native'], rn)
  // Keep the template's native settings and CLI versions. Drop the demo and its unrelated test/lint stack.
  pkg.dependencies = { react: pkg.dependencies.react, 'react-native': rn }
  for (const key of Object.keys(pkg.devDependencies)) {
    if (/jest|eslint|prettier|test-renderer/.test(key)) delete pkg.devDependencies[key]
  }
  write(join(app, 'package.json'), pkg)
  const id = 'com.nucss.compat.' + profile + '.v' + rn.replaceAll('.', '')
  const edit = (file: string, replace: (text: string) => string) => writeFileSync(join(app, file), replace(read(join(app, file))))
  edit('android/app/build.gradle', text => text.replace('applicationId "com.helloworld"', 'applicationId "' + id + '"'))
  edit('android/gradle.properties', text => text.replace(/^reactNativeArchitectures=.*$/m, 'reactNativeArchitectures=arm64-v8a,x86_64'))
  chmodSync(join(app, 'android/gradlew'), 0o755)
  renameSync(join(app, 'ios/_xcode.env'), join(app, 'ios/.xcode.env'))
  prepareScenes(join(app, 'ios/HelloWorld'), rn)
  renameSync(join(app, '_watchmanconfig'), join(app, '.watchmanconfig'))
  edit('ios/HelloWorld.xcodeproj/project.pbxproj', text => {
    const project = text.replaceAll(/PRODUCT_BUNDLE_IDENTIFIER = [^;]+;/g, 'PRODUCT_BUNDLE_IDENTIFIER = ' + id + ';')
    return profile === 'full' ? project.replaceAll('IPHONEOS_DEPLOYMENT_TARGET = 15.1;', 'IPHONEOS_DEPLOYMENT_TARGET = 16.0;') : project
  })
  if (profile === 'full') edit('ios/Podfile', text => text.replace('platform :ios, min_ios_version_supported', "platform :ios, '16.0'"))
  const { name } = profiles[profile]
  writeFileSync(join(app, 'metro.config.js'), [
    "const { getDefaultConfig } = require('@react-native/metro-config')",
    "const { withNucss } = require('" + name + "/metro')",
    'module.exports = withNucss({ ...getDefaultConfig(__dirname), maxWorkers: 2 })', '',
  ].join('\n'))
  write(join(app, 'tsconfig.json'), {
    extends: '@react-native/typescript-config',
    compilerOptions: { jsx: 'react-jsx', jsxImportSource: name, types: ['react-native', name + '/css'] },
    include: ['App.tsx'],
  })
  renderSample(app, profile, tailwind)
  return { app, id, pkg }
}

export function renderSample(app: string, profile: Profile, tailwind: boolean) {
  const full = profile === 'full'
  const layers = '<View className="back"><View className={changed ? undefined : "blend"} /></View>'
  writeFileSync(join(app, 'App.tsx'), read(join(here, 'App.tsx')).replace('PROFILE', profile).replace('{/* FULL */}', full ? layers : ''))
  writeFileSync(join(app, 'styles.css'), (tailwind ? '@import "@nucss/tailwind";\n' : '') + read(join(here, 'styles.css')) +
    (full ? '.back { background-color: red; width: 64px; height: 24px; }\n.blend { width: 32px; height: 24px; background-color: blue; mix-blend-mode: plus-lighter; }\n' : ''))
}

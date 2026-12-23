import assert from 'node:assert/strict'
import { existsSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { read } from './verify'

const manifest = `	<key>UIApplicationSceneManifest</key>
	<dict>
		<key>UIApplicationSupportsMultipleScenes</key>
		<false/>
		<key>UISceneConfigurations</key>
		<dict>
			<key>UIWindowSceneSessionRoleApplication</key>
			<array>
				<dict>
					<key>UISceneConfigurationName</key>
					<string>Default Configuration</string>
					<key>UISceneDelegateClassName</key>
					<string>$(PRODUCT_MODULE_NAME).SceneDelegate</string>
				</dict>
			</array>
		</dict>
	</dict>`

function replaceOnce(source: string, before: string, after: string) {
  assert.equal(source.split(before).length, 2, 'unexpected iOS template around ' + before.trim())
  return source.replace(before, after)
}

// SDK 27 needs scene-based startup. Keep prepare portable and independent of the build host's Xcode.
// Both older templates share the same launch method and factory API, without RN 0.88's connectionOptions.
export function prepareScenes(dir: string, rn: string) {
  const info = join(dir, 'Info.plist')
  const app = join(dir, 'AppDelegate.swift')
  const scene = join(dir, 'SceneDelegate.swift')
  const plist = read(info)
  const swift = read(app)
  if (rn === '0.88.2' || rn === '0.89.1') {
    const source = existsSync(scene) ? read(scene) : ''
    assert(plist.includes(manifest) && source.includes('class SceneDelegate:') && source.includes('UIWindowSceneDelegate')
      && source.includes('UIWindow(windowScene: windowScene)') && source.includes('willConnectTo session: UISceneSession')
      && source.includes('startReactNative(') && !swift.includes('startReactNative('),
      'expected the RN ' + rn + ' scene lifecycle')
    return
  }
  assert(rn === '0.86.3' || rn === '0.87.0', 'unknown iOS template')
  assert(!existsSync(scene) && !plist.includes('UIApplicationSceneManifest') && !swift.includes('UIScene'),
    'unexpected scene lifecycle in legacy iOS template')
  const launch = `  func application(
    _ application: UIApplication,
    didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil
  ) -> Bool {`
  const connect = `  func scene(
    _ scene: UIScene,
    willConnectTo session: UISceneSession,
    options _: UIScene.ConnectionOptions
  ) {
    guard let windowScene = scene as? UIWindowScene else { return }`
  // Keep SceneDelegate in the existing compilation unit and retain the template's factory and bundle resolver.
  const start = replaceOnce(swift, launch, connect)
  const delegates = replaceOnce(start, 'class AppDelegate: UIResponder, UIApplicationDelegate {\n  var window: UIWindow?',
    `class AppDelegate: UIResponder, UIApplicationDelegate {
${launch}
    return true
  }
}

class SceneDelegate: UIResponder, UIWindowSceneDelegate {
  var window: UIWindow?`)
  const window = replaceOnce(delegates, 'UIWindow(frame: UIScreen.main.bounds)', 'UIWindow(windowScene: windowScene)')
  const factory = `factory.startReactNative(
      withModuleName: "HelloWorld",
      in: window,`
  const source = replaceOnce(window, factory + '\n      launchOptions: launchOptions\n    )\n\n    return true',
    factory + '\n      launchOptions: nil\n    )')
  const key = '\t<key>UILaunchStoryboardName</key>'
  const updated = replaceOnce(plist, key, manifest + '\n' + key)
  writeFileSync(app, source)
  writeFileSync(info, updated)
}

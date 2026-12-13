import React
import React_RCTAppDelegate
import ReactAppDependencyProvider
import UIKit

class SceneDelegate: RCTDefaultReactNativeFactoryDelegate, UIWindowSceneDelegate {
  var window: UIWindow?
  var reactNativeFactory: RCTReactNativeFactory?

  func scene(
    _ scene: UIScene,
    willConnectTo session: UISceneSession,
    options connectionOptions: UIScene.ConnectionOptions
  ) {
    guard let windowScene = scene as? UIWindowScene else {
      return
    }

    dependencyProvider = RCTAppDependencyProvider()
    reactNativeFactory = RCTReactNativeFactory(delegate: self)
    window = UIWindow(windowScene: windowScene)

    #if DEBUG
    let devMenuConfiguration = RCTDevMenuConfiguration(
      devMenuEnabled: true,
      shakeGestureEnabled: true,
      keyboardShortcutsEnabled: true
    )
    reactNativeFactory?.devMenuConfiguration = devMenuConfiguration
    #endif

    reactNativeFactory?.startReactNative(
      withModuleName: "RnFullBench",
      in: window,
      initialProperties: launchBenchProperties(),
      connectionOptions: connectionOptions
    )
  }

  private func launchBenchProperties() -> [String: Any]? {
    var props: [String: Any] = [:]
    let fm = FileManager.default
    if let docs = fm.urls(for: .documentDirectory, in: .userDomainMask).first {
      let configURL = docs.appendingPathComponent("nuc-bench-1000-config.json")
      if let data = try? Data(contentsOf: configURL),
         let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
        for (k, v) in json {
          props[k] = v
        }
        try? fm.removeItem(at: configURL)
      }
    }
    let keys = [
      "NucBench1000",
      "NucBenchRuns",
      "NucBenchSizes",
      "NucBenchMode",
      "NucBenchOnly",
      "NucBenchDelay",
      "NucBenchResultFile",
      "NucSmokeResultFile",
      "NucSmokeOnly",
    ]
    let defaults = UserDefaults.standard
    for key in keys {
      if let value = defaults.object(forKey: key) {
        props[key] = value
      }
    }
    return props.isEmpty ? nil : props
  }

  func scene(_ scene: UIScene, openURLContexts URLContexts: Set<UIOpenURLContext>) {
    RCTLinkingManager.scene(scene, openURLContexts: URLContexts)
  }

  func scene(_ scene: UIScene, continue userActivity: NSUserActivity) {
    RCTLinkingManager.scene(scene, continue: userActivity)
  }

  override func bundleURL() -> URL? {
    #if DEBUG
    let settings = RCTBundleURLProvider.sharedSettings()
    let port = ProcessInfo.processInfo.environment["RCT_METRO_PORT"] ?? "8086"
    settings.jsLocation = "127.0.0.1:\(port)"
    return settings.jsBundleURL(forBundleRoot: "index")
    #else
    return Bundle.main.url(forResource: "main", withExtension: "jsbundle")
    #endif
  }
}

import Foundation
internal import NitroModules

final class HybridLaunchArgs: HybridLaunchArgsSpec {
  func get(name: String) throws -> String {
    // Launch arguments (`-Name value`) are UserDefaults' argument domain.
    UserDefaults.standard.volatileDomain(forName: UserDefaults.argumentDomain)[name] as? String ?? ""
  }
}

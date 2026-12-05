internal import Foundation

/// Counters for the measurements of docs/internals/MOTION.md ("Layout per frame"), kept only with
/// `-NitroCssMotionStats YES` on the command line.
@MainActor
enum MotionStats {
  static let on = UserDefaults.standard.bool(forKey: "NitroCssMotionStats")
  /// Painted views that got a new size, since the app started.
  static var resized = 0
}

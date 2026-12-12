internal import Foundation

/// Counters for the measurements of docs/internals/MOTION.md ("Layout per frame"), kept only with
/// `-NitroCssMotionStats YES` or `-NucRnMotionStats YES` on the command line.
@MainActor
enum MotionStats {
  static let on =
    UserDefaults.standard.bool(forKey: "NitroCssMotionStats")
    || UserDefaults.standard.bool(forKey: "NucRnMotionStats")
  /// Painted views that got a new size, since the app started.
  static var resized = 0
  /// Sets of background or mask layers made and drawn again (`LayersPainter.update`), since the app started.
  static var redrawn = 0
}

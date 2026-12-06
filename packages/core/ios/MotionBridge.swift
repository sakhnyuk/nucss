internal import NitroUIRenderer
internal import QuartzCore
internal import UIKit

/// The engine's animator hooks (nucss_engine.h, docs/internals/MOTION.md): `now` is Core Animation's
/// clock; `motion` gets a node's motion records for the view that owns it, immediately before the
/// paint batch they belong to; `schedule` asks for `nuc_motion_tick` (0 no longer, 1 every display
/// frame, 2 once in `delay` seconds); `event` gets the motion events of nodes that listen.
@_silgen_name("nuc_set_animator")
private func nuc_set_animator(
  _ now: @convention(c) () -> Double,
  _ motion: @convention(c) (UnsafeMutableRawPointer?, UnsafePointer<UInt8>?, Int) -> Void,
  _ schedule: @convention(c) (UInt8, Double) -> Void,
  _ event: (@convention(c) (OpaquePointer?, UInt8, UnsafePointer<CChar>?, Int, Double) -> Void)?)

@_silgen_name("nuc_motion_tick")
private func nuc_motion_tick(_ now: Double)

/// `prefers-reduced-motion` for the stylesheet's media queries.
@_silgen_name("nuc_set_reduced_motion")
private func nuc_set_reduced_motion(_ reduce: Bool)

enum MotionBridge {
  private static var registered = false

  /// Registers the animator once, with the painter.
  static func register() {
    if registered { return }
    registered = true
    nuc_set_animator(
      { CACurrentMediaTime() },
      { owner, bytes, length in
        guard let host = PaintBridge.host(of: owner), let bytes else { return }
        CssPaint.motion(records: UnsafeRawBufferPointer(start: bytes, count: length), to: host.view)
      },
      { mode, delay in
        MainActor.assumeIsolated { MotionClock.shared.schedule(mode: mode, delay: delay) }
      },
      // Events go to the package's JS layer (`nuc_set_motion_listener`, cpp/HybridCssEngine.cpp).
      nil)
    // The user's "Reduce Motion" setting is the `prefers-reduced-motion` media feature: the
    // stylesheet decides what it means, as on the web.
    nuc_set_reduced_motion(UIAccessibility.isReduceMotionEnabled)
    NotificationCenter.default.addObserver(
      forName: UIAccessibility.reduceMotionStatusDidChangeNotification, object: nil, queue: .main
    ) { _ in
      nuc_set_reduced_motion(UIAccessibility.isReduceMotionEnabled)
    }
  }
}

/// What wakes the engine for motion it runs itself: a display link while it animates layout, a
/// timer for one moment (a discrete value's flip). Compositor animations need neither: Core
/// Animation plays them in the render server.
@MainActor
final class MotionClock: NSObject {
  static let shared = MotionClock()
  private var link: CADisplayLink?
  private var timer: Timer?

  func schedule(mode: UInt8, delay: Double) {
    timer?.invalidate()
    timer = nil
    switch mode {
    case 1:
      guard link == nil else { return }
      let l = CADisplayLink(target: self, selector: #selector(frame(_:)))
      let top = Float(max(UIScreen.main.maximumFramesPerSecond, 60))
      l.preferredFrameRateRange = CAFrameRateRange(minimum: min(60, top), maximum: top, preferred: top)
      // The common modes: a scroll in progress must not stop a layout animation.
      l.add(to: .main, forMode: .common)
      link = l
      if statsOn { redrawnBefore = MotionStats.redrawn }
    case 2:
      stopLink()
      let t = Timer(timeInterval: max(delay, 0), repeats: false) { _ in
        nuc_motion_tick(CACurrentMediaTime())
      }
      RunLoop.main.add(t, forMode: .common)
      timer = t
    default:
      stopLink()
    }
  }

  private func stopLink() {
    guard link != nil else { return }
    link?.invalidate()
    link = nil
    reportStats()
  }

  @objc private func frame(_ link: CADisplayLink) {
    // The time of the frame being drawn, on the clock of `now` (CACurrentMediaTime).
    let t0 = statsOn ? CACurrentMediaTime() : 0
    let resized = MotionStats.resized
    nuc_motion_tick(link.targetTimestamp)
    if statsOn {
      ticks.append(CACurrentMediaTime() - t0)
      stamps.append(link.timestamp)
      resizes.append(MotionStats.resized - resized)
      // Every layer set drawn again since the last frame: in that frame's tick, its commit, a settle after it.
      redraws.append(MotionStats.redrawn - redrawnBefore)
      redrawnBefore = MotionStats.redrawn
    }
  }

  // MARK: Measuring (docs/internals/MOTION.md, "Layout per frame")

  /// `-NitroCssMotionStats YES` on the command line: when a run of frames ends, how long the
  /// engine's ticks took (layout and frame delivery included), how regular the frames were and
  /// how many painted views a tick gave a new size and how many sets of background or mask layers
  /// were drawn again go to the log.
  private let statsOn = MotionStats.on
  private var ticks: [Double] = []
  private var stamps: [Double] = []
  private var resizes: [Int] = []
  private var redraws: [Int] = []
  private var redrawnBefore = MotionStats.redrawn

  private func reportStats() {
    guard statsOn else { return }
    // What the last frame's commit and the settles after it drew.
    if !redraws.isEmpty { redraws[redraws.count - 1] += MotionStats.redrawn - redrawnBefore }
    redrawnBefore = MotionStats.redrawn
    guard ticks.count > 1 else { return }
    let ms = ticks.sorted().map { $0 * 1000 }
    // Without the first gap: a new display link's first timestamp is the last frame the screen
    // drew, which may be long ago.
    let gaps = zip(stamps.dropFirst(2), stamps.dropFirst()).map { ($0 - $1) * 1000 }.sorted()
    guard !gaps.isEmpty else { return }
    func at(_ v: [Double], _ q: Double) -> Double { v[min(Int(Double(v.count) * q), v.count - 1)] }
    // The views resized in the slowest tick, and the most in any tick.
    let slowest = ticks.indices.max { ticks[$0] < ticks[$1] } ?? 0
    NSLog("nucss motion stats: %d frames; tick ms p50 %.3f p95 %.3f max %.3f; frame gap ms p50 %.2f p95 %.2f max %.2f; views resized: %d in the slowest tick, at most %d, median %d; layer sets drawn again: %d in the run, at most %d in a frame",
          ms.count, at(ms, 0.5), at(ms, 0.95), ms[ms.count - 1], at(gaps, 0.5), at(gaps, 0.95), gaps[gaps.count - 1],
          resizes[slowest], resizes.max() ?? 0, resizes.sorted()[resizes.count / 2],
          redraws.reduce(0, +), redraws.max() ?? 0)
    ticks.removeAll(keepingCapacity: true)
    stamps.removeAll(keepingCapacity: true)
    resizes.removeAll(keepingCapacity: true)
    redraws.removeAll(keepingCapacity: true)
  }
}

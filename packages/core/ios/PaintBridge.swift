internal import NitroModules
internal import NitroUIRenderer
internal import UIKit
internal import os

/// The engine's painter hooks (nucss_engine.h): `paint` gets a node's changed visual
/// properties as records (see ios/Paint), `resized` says a painted view got a new size,
/// `textChanged` says a painted label built its text again. All get the node's owner: the view
/// NitroUI binds to the node to receive its frames.
@_silgen_name("nuc_set_painter")
private func nuc_set_painter(
  _ paint: @convention(c) (UnsafeMutableRawPointer?, UnsafePointer<UInt8>?, Int) -> Void,
  _ resized: @convention(c) (UnsafeMutableRawPointer?) -> Void,
  _ textChanged: @convention(c) (UnsafeMutableRawPointer?) -> Void)

/// The painter's work as signpost intervals (Instruments' os_signpost instrument; nuc-bench, docs/internals/BENCH.md):
/// `paint` and `resized` per view. A dynamic-tracing category is off until a tool records it, and each interval
/// first checks that: ~11 ns a call when off (on a Mac), where an always-on category costs ~490 ns.
private let signposter = OSSignposter(subsystem: "nucss", category: .dynamicTracing)

enum PaintBridge {
  private static var registered = false

  /// Registers the painter once; called when the package's native objects are created.
  static func register() {
    if registered { return }
    registered = true
    nuc_set_painter(
      { owner, bytes, length in
        guard let host = PaintBridge.host(of: owner), let bytes else { return }
        let interval = signposter.isEnabled ? signposter.beginInterval("paint") : nil
        defer { if let interval { signposter.endInterval("paint", interval) } }
        CssPaint.apply(records: UnsafeRawBufferPointer(start: bytes, count: length), to: host.view)
        PaintBridge.syncCorners(host)
        PaintBridge.syncTextAlign(host)
        PaintBridge.syncObjectFit(host)
        PaintBridge.syncRunTouches(host)
      },
      { owner in
        guard let host = PaintBridge.host(of: owner) else { return }
        let interval = signposter.isEnabled ? signposter.beginInterval("resized") : nil
        defer { if let interval { signposter.endInterval("resized", interval) } }
        CssPaint.resized(host.view)
        PaintBridge.syncCorners(host)
        PaintBridge.syncObjectFit(host)
      },
      { owner in
        // NitroUI's label built its text from its props again: the CSS text styles go back over it; a text field
        // got its placeholder again: its `::placeholder` styles.
        guard let host = PaintBridge.host(of: owner) else { return }
        if let label = host.view as? UILabel {
          CssPaint.reapplyText(label)
        } else if host.view is UITextField || host.view is UITextView {
          CssPaint.reapplyPlaceholder(host.view)
        }
      })
  }

  /// NitroUI's container sets its layer's corner radius again on every layout, from its
  /// `cornerRadius` prop: the radius the paint chose goes to that prop too, as the `style` prop's
  /// `cornerRadius` would (CSS sets it only where the `style` prop doesn't).
  private static func syncCorners(_ host: any NitroUIRenderer.View) {
    // Our own view's corners are the painter's alone (its inline radius is the painter's too).
    if host.view is CssUIView { return }
    guard let radius = CssPaint.layerCornerRadius(host.view),
          let spec = host as? any HybridViewSpec,
          spec.cornerRadius != Double(radius) else { return }
    spec.cornerRadius = Double(radius)
  }

  /// NitroUI's label sets its alignment again on every layout, from its `textAlign` prop: the
  /// CSS `text-align` (and default `start` under CSS `direction: rtl`) goes to that prop, as the prop
  /// itself would (CSS sets it only where the inline prop doesn't). Physical `left`/`right` and
  /// CSS-directional `start`/`end` are mapped onto NitroUI's `TextAlignment` relative to the label's
  /// UIKit layout direction.
  private static func syncTextAlign(_ host: any NitroUIRenderer.View) {
    guard let label = host.view as? UILabel, let state = CssPaint.textAlignState(label) else { return }
    let cssRtl = state.direction == .rtl
    let viewRtl = state.direction != nil ? cssRtl : (label.effectiveUserInterfaceLayoutDirection == .rightToLeft)

    func mapRich(_ kw: CssPaint.CssTextAlign) -> CssTextAlignment {
      switch kw {
      case .start: cssRtl == viewRtl ? .start : .end
      case .end: cssRtl == viewRtl ? .end : .start
      case .left: viewRtl ? .end : .start
      case .right: viewRtl ? .start : .end
      case .center: .center
      case .justify: .justify
      }
    }

    func mapLabel(_ kw: CssPaint.CssTextAlign) -> TextAlignment {
      switch kw {
      case .start: cssRtl == viewRtl ? .start : .end
      case .end: cssRtl == viewRtl ? .end : .start
      case .left: viewRtl ? .end : .start
      case .right: viewRtl ? .start : .end
      case .center: .center
      case .justify: .justify
      }
    }

    // A text with runs is a label of our own class, with the same prop and the same rule.
    if let rich = host as? HybridCssRichText {
      let want: CssTextAlignment?
      if let k = state.align, let kw = CssPaint.CssTextAlign(rawValue: k) {
        CssPaint.setSyncedAlignForDirection(label, false)
        want = mapRich(kw)
      } else if state.alignTouched {
        if cssRtl {
          CssPaint.setSyncedAlignForDirection(label, true)
          want = mapRich(.start)
        } else {
          CssPaint.setSyncedAlignForDirection(label, false)
          want = nil
        }
      } else {
        guard rich.textAlign == nil || state.syncedForDirection else { return }
        if cssRtl {
          CssPaint.setSyncedAlignForDirection(label, true)
          want = mapRich(.start)
        } else {
          CssPaint.setSyncedAlignForDirection(label, false)
          want = nil
        }
      }
      if rich.textAlign != want {
        rich.textAlign = want
        do { try rich.afterUpdate() } catch { CssPaint.report("label afterUpdate: \(error)") }
        CssPaint.reapplyText(label)
      }
      return
    }
    guard let spec = host as? any HybridLabelSpec else { return }
    let want: TextAlignment?
    if let k = state.align, let kw = CssPaint.CssTextAlign(rawValue: k) {
      CssPaint.setSyncedAlignForDirection(label, false)
      want = mapLabel(kw)
    } else if state.alignTouched {
      if cssRtl {
        CssPaint.setSyncedAlignForDirection(label, true)
        want = mapLabel(.start)
      } else {
        CssPaint.setSyncedAlignForDirection(label, false)
        want = nil
      }
    } else {
      guard spec.textAlign == nil || state.syncedForDirection else { return }
      if cssRtl {
        CssPaint.setSyncedAlignForDirection(label, true)
        want = mapLabel(.start)
      } else {
        CssPaint.setSyncedAlignForDirection(label, false)
        want = nil
      }
    }
    if spec.textAlign != want {
      // The setter, then `afterUpdate` (the label builds its text again there), then the CSS text
      // styles over it, as after any prop update.
      spec.textAlign = want
      do { try spec.afterUpdate() } catch { CssPaint.report("label afterUpdate: \(error)") }
      CssPaint.reapplyText(label)
    }
  }

  /// A text that can be pressed, or whose runs can be or read `:active`, takes touches (`TextHit`); another doesn't.
  private static func syncRunTouches(_ host: any NitroUIRenderer.View) {
    guard let label = host.view as? UILabel else { return }
    let takes = CssPaint.textTakesTouches(label)
    guard takes || label.gestureRecognizers?.contains(where: { $0 is RunTouchObserver }) == true else { return }
    let node = OpaquePointer(bitPattern: UInt(host.layoutNodePtr.bitPattern))
    MainActor.assumeIsolated { TextHit.sync(label, node: node, takesTouches: takes) }
  }

  /// `object-fit` through NitroUI's image view's `resizeMode` prop, as the prop itself would (CSS
  /// sets it only where the prop doesn't): `fill` stretches, `none` centers at the picture's size.
  /// SHORTCUT: `scale-down` is `contain`, right for a picture larger than its box; one smaller is
  /// scaled up instead of shown at its size. Deciding needs the picture's natural size, which
  /// NitroUI's loader doesn't give (it decodes the picture to the view's size and mode).
  private static func syncObjectFit(_ host: any NitroUIRenderer.View) {
    guard let imageView = host.view as? UIImageView, let keyword = CssPaint.objectFit(imageView),
          let spec = host as? any HybridImageViewSpec else { return }
    let want: ResizeMode? = switch keyword.flatMap({ CssPaint.CssObjectFit(rawValue: $0) }) {
    case .fill?: .stretch
    case .contain?: .contain
    case .cover?: .cover
    case .unscaled?: .center
    case .scaleDown?: .contain
    case nil: nil
    }
    if spec.resizeMode != want {
      // As NitroUI's renderer applies a prop: the setter, then `afterUpdate`, where the view loads
      // its picture again for the new mode.
      spec.resizeMode = want
      do { try spec.afterUpdate() } catch { CssPaint.report("image afterUpdate: \(error)") }
    }
  }

  /// A node's owner as NitroUI's view. NitroUI binds the owner with `Unmanaged.passUnretained(view as
  /// AnyObject)` (LayoutNode.bindFrameOwner); the owner outlives its node.
  static func host(of owner: UnsafeMutableRawPointer?) -> (any NitroUIRenderer.View)? {
    guard let owner else { return nil }
    let object = Unmanaged<AnyObject>.fromOpaque(owner).takeUnretainedValue()
    return object as? any NitroUIRenderer.View
  }
}


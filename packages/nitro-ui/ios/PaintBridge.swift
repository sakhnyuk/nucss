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

/// Batched delivery of `NUCPaintItem` (`{ void* target; const uint8_t* records; size_t length; }`)
/// from `nucss_engine.h`, passed as `UnsafeRawPointer?` because Swift structs are not `@convention(c)`.
@_silgen_name("nuc_set_paint_batch")
private func nuc_set_paint_batch(
  _ paintBatch: @convention(c) (UnsafeRawPointer?, Int) -> Void)

@_silgen_name("nuc_fonts_changed")
private func nuc_fonts_changed()

/// Connects the platform-independent `CssPaint.Host` hooks to NitroUI's accessibility, interaction lock, and engine.
@MainActor
enum NitroCssHost {
  private static var installed = false

  static func install() {
    if installed { return }
    installed = true
    CssPaint.Host.onCssHiddenChanged = { Accessibility.setCssHidden($0, $1) }
    CssPaint.Host.onHitBlockChanged = { InteractionLock.set($0, reason: .cssHit, blocked: $1) }
    CssPaint.Host.onFontsChanged = { nuc_fonts_changed() }
  }
}

/// The painter's work as signpost intervals (Instruments' os_signpost instrument; nuc-bench, docs/internals/BENCH.md):
/// one `paint` interval per delivered batch (or per view on the non-batched fallback path). A dynamic-tracing
/// category is off until a tool records it, and each interval first checks that: ~11 ns a call when off (on a Mac),
/// where an always-on category costs ~490 ns.
private let signposter = OSSignposter(subsystem: "nucss", category: .dynamicTracing)

enum PaintBridge {
  private static var registered = false

  /// Registers the painter once; called when the package's native objects are created.
  static func register() {
    if registered { return }
    registered = true
    MainActor.assumeIsolated { NitroCssHost.install() }
    nuc_set_painter(
      { owner, bytes, length in
        guard let host = PaintBridge.host(of: owner), let bytes else { return }
        let interval = signposter.isEnabled ? signposter.beginInterval("paint") : nil
        defer { if let interval { signposter.endInterval("paint", interval) } }
        MainActor.assumeIsolated {
          guard let paint = CssPaint.applyAndReturn(records: UnsafeRawBufferPointer(start: bytes, count: length), to: host.view) else {
            return
          }
          PaintBridge.syncCorners(host, paint: paint)
          PaintBridge.syncTextAlign(host, paint: paint)
          PaintBridge.syncObjectFit(host, paint: paint)
          PaintBridge.syncRunTouches(host, paint: paint)
        }
      },
      { owner in
        guard let host = PaintBridge.host(of: owner) else { return }
        let interval = signposter.isEnabled ? signposter.beginInterval("resized") : nil
        defer { if let interval { signposter.endInterval("resized", interval) } }
        MainActor.assumeIsolated {
          guard let paint = CssPaint.resizedAndReturn(host.view) else { return }
          PaintBridge.syncCorners(host, paint: paint)
          PaintBridge.syncObjectFit(host, paint: paint)
        }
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
    nuc_set_paint_batch { raw, count in
      guard let raw, count > 0 else { return }
      let interval = signposter.isEnabled ? signposter.beginInterval("paint") : nil
      defer { if let interval { signposter.endInterval("paint", interval) } }
      let word = MemoryLayout<Int>.size
      let itemStride = 3 * word
      MainActor.assumeIsolated {
        for i in 0..<count {
          let base = raw.advanced(by: i * itemStride)
          let target = base.load(as: UnsafeMutableRawPointer?.self)
          let records = base.load(fromByteOffset: word, as: UnsafePointer<UInt8>?.self)
          let length = base.load(fromByteOffset: 2 * word, as: Int.self)
          guard let host = PaintBridge.host(of: target) else { continue }
          if length == 0 {
            guard let paint = CssPaint.resizedAndReturn(host.view) else { continue }
            PaintBridge.syncCorners(host, paint: paint)
            PaintBridge.syncObjectFit(host, paint: paint)
          } else if let bytes = records {
            guard let paint = CssPaint.applyAndReturn(
              records: UnsafeRawBufferPointer(start: bytes, count: length),
              to: host.view
            ) else { continue }
            PaintBridge.syncCorners(host, paint: paint)
            PaintBridge.syncTextAlign(host, paint: paint)
            PaintBridge.syncObjectFit(host, paint: paint)
            PaintBridge.syncRunTouches(host, paint: paint)
          }
        }
      }
    }
  }

  /// NitroUI's container sets its layer's corner radius again on every layout, from its
  /// `cornerRadius` prop: the radius the paint chose goes to that prop too, as the `style` prop's
  /// `cornerRadius` would (CSS sets it only where the `style` prop doesn't).
  @MainActor
  private static func syncCorners(_ host: any NitroUIRenderer.View, paint: CssPaint.ViewPaint) {
    // Our own view's corners are the painter's alone (its inline radius is the painter's too).
    if host.view is CssUIView { return }
    guard let radius = paint.box?.layerCornerRadius,
          let spec = host as? any HybridViewSpec,
          spec.cornerRadius != Double(radius) else { return }
    spec.cornerRadius = Double(radius)
  }

  /// NitroUI's label sets its alignment again on every layout, from its `textAlign` prop: the
  /// CSS `text-align` (and default `start` under CSS `direction: rtl`) goes to that prop, as the prop
  /// itself would (CSS sets it only where the inline prop doesn't). Physical `left`/`right` and
  /// CSS-directional `start`/`end` are mapped onto NitroUI's `TextAlignment` relative to the label's
  /// UIKit layout direction.
  @MainActor
  private static func syncTextAlign(_ host: any NitroUIRenderer.View, paint: CssPaint.ViewPaint) {
    guard let label = host.view as? UILabel, let text = paint.text, text.alignTouched || text.directionTouched else { return }
    let alignCode: UInt16? = if case .keyword(let k)? = text.align { k } else { nil }
    let cssRtl = text.direction == .rtl
    let viewRtl = text.direction != nil ? cssRtl : (label.effectiveUserInterfaceLayoutDirection == .rightToLeft)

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
      if let k = alignCode, let kw = CssPaint.CssTextAlign(rawValue: k) {
        text.syncedAlignForDirection = false
        want = mapRich(kw)
      } else if text.alignTouched {
        if cssRtl {
          text.syncedAlignForDirection = true
          want = mapRich(.start)
        } else {
          text.syncedAlignForDirection = false
          want = nil
        }
      } else {
        guard rich.textAlign == nil || text.syncedAlignForDirection else { return }
        if cssRtl {
          text.syncedAlignForDirection = true
          want = mapRich(.start)
        } else {
          text.syncedAlignForDirection = false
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
    if let k = alignCode, let kw = CssPaint.CssTextAlign(rawValue: k) {
      text.syncedAlignForDirection = false
      want = mapLabel(kw)
    } else if text.alignTouched {
      if cssRtl {
        text.syncedAlignForDirection = true
        want = mapLabel(.start)
      } else {
        text.syncedAlignForDirection = false
        want = nil
      }
    } else {
      guard spec.textAlign == nil || text.syncedAlignForDirection else { return }
      if cssRtl {
        text.syncedAlignForDirection = true
        want = mapLabel(.start)
      } else {
        text.syncedAlignForDirection = false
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
  @MainActor
  private static func syncRunTouches(_ host: any NitroUIRenderer.View, paint: CssPaint.ViewPaint) {
    guard let label = host.view as? UILabel else { return }
    let takes = paint.text?.runs?.takesTouches ?? false
    guard takes || label.gestureRecognizers?.contains(where: { $0 is RunTouchObserver }) == true else { return }
    let node = OpaquePointer(bitPattern: UInt(host.layoutNodePtr.bitPattern))
    TextHit.sync(label, node: node, takesTouches: takes)
  }

  /// `object-fit` through NitroUI's image view's `resizeMode` prop, as the prop itself would (CSS
  /// sets it only where the prop doesn't): `fill` stretches, `none` centers at the picture's size.
  /// SHORTCUT: `scale-down` is `contain`, right for a picture larger than its box; one smaller is
  /// scaled up instead of shown at its size. Deciding needs the picture's natural size, which
  /// NitroUI's loader doesn't give (it decodes the picture to the view's size and mode).
  @MainActor
  private static func syncObjectFit(_ host: any NitroUIRenderer.View, paint: CssPaint.ViewPaint) {
    guard paint.objectFitTouched, host.view is UIImageView,
          let spec = host as? any HybridImageViewSpec else { return }
    let want: ResizeMode? = switch paint.objectFit.flatMap({ CssPaint.CssObjectFit(rawValue: $0) }) {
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


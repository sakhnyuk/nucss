internal import Darwin
internal import Foundation
internal import NitroModules
internal import os
internal import NitroUIRenderer
internal import QuartzCore
internal import UIKit

/// nuc-bench's probe on iOS: what UIKit and Core Animation hold, read back as JSON (src/CssProbe.nitro.ts).
/// The engine's trace functions, present only in an engine built with its `trace` feature: looked up at run time so
/// an app linking an engine built for users has no reference to them.
private typealias Hook = @convention(c) (UInt8, UnsafePointer<CChar>?) -> Void
private typealias SetHooks = @convention(c) (Hook?, Hook?) -> Void
private typealias TakeJson = @convention(c) () -> UnsafeMutablePointer<CChar>?
private typealias Free = @convention(c) (UnsafeMutablePointer<CChar>?) -> Void
/// `nuc_node_measure`: a node's own measure function under given constraints.
private typealias Measure = @convention(c) (
  UnsafeMutableRawPointer?, Float, Int32, Float, Int32, UnsafeMutablePointer<Float>?, UnsafeMutablePointer<Float>?
) -> Bool
private func symbol<T>(_ name: String, as: T.Type) -> T? {
  guard let s = dlsym(UnsafeMutableRawPointer(bitPattern: -2), name) else { return nil }  // RTLD_DEFAULT
  return unsafeBitCast(s, to: T.self)
}

/// The engine's stage-wide phases as signpost intervals (Instruments' os_signpost instrument), named as nuc-bench
/// names them. One thread (the UI thread) calls: a stack of open intervals is enough.
private let signposter = OSSignposter(subsystem: "nucss", category: .dynamicTracing)
private var open: [OSSignpostIntervalState?] = []
private let began: Hook = { _, name in
  guard signposter.isEnabled, let name else {
    open.append(nil)
    return
  }
  let text = String(cString: name)
  open.append(signposter.beginInterval("engine", id: signposter.makeSignpostID(), "\(text, privacy: .public)"))
}
private let ended: Hook = { _, _ in
  guard let popped = open.popLast(), let state = popped else { return }
  signposter.endInterval("engine", state)
}

final class HybridCssProbe: HybridCssProbeSpec {
  private var announcementObserver: NSObjectProtocol?
  private let lastAnnouncements = NSMapTable<UIView, NSDictionary>.weakToStrongObjects()

  override init() throws {
    try super.init()
    symbol("nuc_trace_set_hooks", as: SetHooks.self)?(began, ended)
    announcementObserver = NotificationCenter.default.addObserver(
      forName: Notification.Name("nucss.a11y.announcement"),
      object: nil,
      queue: .main
    ) { [weak self] note in
      guard let view = note.object as? UIView, let info = note.userInfo as? [String: Any] else { return }
      self?.lastAnnouncements.setObject(info as NSDictionary, forKey: view)
    }
  }

  deinit {
    if let obs = announcementObserver { NotificationCenter.default.removeObserver(obs) }
  }

  func engineTrace() throws -> String {
    guard let take = symbol("nuc_trace_take_json", as: TakeJson.self), let free = symbol("nuc_trace_free", as: Free.self),
      let json = take()
    else { return "" }
    defer { free(json) }
    return String(cString: json)
  }

  func read(view: any HybridViewSpec) throws -> String {
    guard let host = view as? any NitroUIRenderer.View else { return "null" }
    var json = describe(host.view)
    // The grid frames are snapped to (px per point): what a frame read here is compared on (values.ts `snappedFrame`).
    json["pixelScale"] = Double(host.view.window?.screen.scale ?? host.view.traitCollection.displayScale)
    let data = try JSONSerialization.data(withJSONObject: json, options: [.sortedKeys])
    return String(decoding: data, as: UTF8.self)
  }

  func now() throws -> Double {
    Double(DispatchTime.now().uptimeNanoseconds)
  }

  func argument(name: String) throws -> String {
    UserDefaults.standard.string(forKey: name) ?? ""
  }

  /// The bench's steps as signpost intervals (`bench`), beside the painter's and the engine's.
  private var sections: [OSSignpostIntervalState?] = []

  func section(name: String, begin: Bool) throws {
    if begin {
      guard signposter.isEnabled else {
        sections.append(nil)
        return
      }
      sections.append(signposter.beginInterval("bench", id: signposter.makeSignpostID(), "\(name, privacy: .public)"))
    } else if let popped = sections.popLast(), let state = popped {
      signposter.endInterval("bench", state)
    }
  }

  /// UIKit lays out what asks for it at the next pass: nothing stays pending as on Android.
  func pendingLayout(view: any HybridViewSpec) throws -> String {
    "[]"
  }

  /// The iOS painter follows trait changes through UIKit's own trait callbacks: nothing to call here.
  func colorSchemeChanged() throws {}

  func write(name: String, contents: String) throws -> String {
    let dir = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
    let url = dir.appendingPathComponent(name)
    try contents.write(to: url, atomically: true, encoding: .utf8)
    return url.path
  }

  /// Snapshot the whole scene on the renderer's UI thread, then encode off that thread.
  func capture(view: any HybridViewSpec) throws -> any Promise<String> {
    let v = view.view
    guard let window = v.window else {
      throw NSError(domain: "CssProbe.detached", code: 1)
    }
    let rect = v.convert(v.bounds, to: window)
    let scale = window.screen.scale
    guard !rect.isEmpty, window.bounds.contains(rect), rect.size == v.bounds.size else {
      throw NSError(domain: "CssProbe.invalidCaptureBounds", code: 1)
    }
    let format = UIGraphicsImageRendererFormat()
    format.scale = scale
    format.preferredRange = .standard
    var complete = false
    let image = UIGraphicsImageRenderer(size: rect.size, format: format).image { _ in
      complete = v.drawHierarchy(in: v.bounds, afterScreenUpdates: true)
    }
    guard complete, let cg = image.cgImage else {
      throw NSError(domain: "CssProbe.incompleteHierarchy", code: 1)
    }
    return .parallel {
      guard let context = CGContext(data: nil, width: cg.width, height: cg.height,
                                    bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                                    bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else {
        throw NSError(domain: "CssProbe.sRGB", code: 1)
      }
      context.draw(cg, in: CGRect(x: 0, y: 0, width: cg.width, height: cg.height))
      guard let converted = context.makeImage(), let png = UIImage(cgImage: converted).pngData() else {
        throw NSError(domain: "CssProbe.png", code: 1)
      }
      let result: [String: Any] = ["png": png.base64EncodedString(), "scale": scale,
                                   "window": [rect.minX * scale, rect.minY * scale, cg.width, cg.height] as [Any]]
      return String(decoding: try JSONSerialization.data(withJSONObject: result), as: UTF8.self)
    }
  }

  /// Android's system color resources only: none on iOS.
  func systemColor(name: String) throws -> Double { -1 }

  /// The Android check's pixel reading: iOS reads values instead (`read`).
  /// The color the view shows at (`x`, `y`) pt from its top left, its subviews included, as `0xAARRGGBB`: the view as
  /// the screen composites it (`drawHierarchy`: layer masks and compositing filters too, which `CALayer.render`
  /// leaves out), one pixel at the screen's scale. -1 outside it.
  func sample(view: any HybridViewSpec, x: Double, y: Double) throws -> Double {
    guard let v = (view as? any NitroUIRenderer.View)?.view, x >= 0, y >= 0, x < v.bounds.width, y < v.bounds.height else { return -1 }
    let format = UIGraphicsImageRendererFormat()
    format.scale = 1
    format.opaque = false
    let scale = v.traitCollection.displayScale > 0 ? v.traitCollection.displayScale : 1
    // The pixel at the point: the view drawn at its own scale, shifted so the point lands on the one pixel drawn.
    let image = UIGraphicsImageRenderer(size: CGSize(width: 1, height: 1), format: format).image { ctx in
      ctx.cgContext.scaleBy(x: scale, y: scale)
      ctx.cgContext.translateBy(x: -x, y: -y)
      v.drawHierarchy(in: v.bounds, afterScreenUpdates: true)
    }
    guard let cg = image.cgImage else { return -1 }
    var px = [UInt8](repeating: 0, count: 4)
    let drew = px.withUnsafeMutableBytes { raw -> Bool in
      guard let c = CGContext(data: raw.baseAddress, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4,
                              space: CGColorSpace(name: CGColorSpace.sRGB)!,
                              bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return false }
      c.draw(cg, in: CGRect(x: 0, y: 0, width: 1, height: 1))
      return true
    }
    guard drew else { return -1 }
    // Straight color from premultiplied.
    let a = Double(px[3])
    let un = { (v: UInt8) -> UInt32 in a > 0 ? UInt32(min(255, (Double(v) * 255 / a).rounded())) : 0 }
    let argb = (UInt32(px[3]) << 24) | (un(px[0]) << 16) | (un(px[1]) << 8) | un(px[2])
    return Double(argb)
  }

  /// The view's measure function (NitroUI's label for a text), called directly by the engine on its node.
  func measure(view: any HybridViewSpec, width: Double, widthMode: Double, height: Double, heightMode: Double) throws
    -> [Double]
  {
    // The node's address, as the bits of a double (`layoutNodePtr`).
    let bits = view.layoutNodePtr.bitPattern
    guard bits != 0, let call = symbol("nuc_node_measure", as: Measure.self),
      let node = UnsafeMutableRawPointer(bitPattern: UInt(bits))
    else { return [] }
    var w: Float = 0
    var h: Float = 0
    guard call(node, Float(width), Int32(widthMode), Float(height), Int32(heightMode), &w, &h) else { return [] }
    return [Double(w), Double(h)]
  }

  func press(root: any HybridViewSpec, x: Double, y: Double, down: Bool) throws -> Bool { false }

  func hit(root: any HybridViewSpec, x: Double, y: Double, candidates: [any HybridViewSpec]) throws -> Double {
    guard let r = (root as? any NitroUIRenderer.View)?.view else { return -1 }
    let views = candidates.map { ($0 as? any NitroUIRenderer.View)?.view }
    var at = r.hitTest(CGPoint(x: x, y: y), with: nil)
    while let v = at, v !== r.superview {
      if let i = views.firstIndex(where: { $0 === v }) { return Double(i) }
      at = v.superview
    }
    return -1
  }

  /// The platform's scroll view behind a view: the view itself, else the first one below it (a list in a wrapper).
  private func scrollView(_ view: any HybridViewSpec) -> UIScrollView? {
    guard let v = (view as? any NitroUIRenderer.View)?.view else { return nil }
    var queue = [v]
    while !queue.isEmpty {
      let next = queue.removeFirst()
      if let s = next as? UIScrollView { return s }
      queue.append(contentsOf: next.subviews)
    }
    return nil
  }

  func scrollState(view: any HybridViewSpec) throws -> [Double] {
    guard let s = scrollView(view) else { return [] }
    s.layoutIfNeeded()
    let inset = s.adjustedContentInset
    let rangeX = max(0, s.contentSize.width + inset.left + inset.right - s.bounds.width)
    let rangeY = max(0, s.contentSize.height + inset.top + inset.bottom - s.bounds.height)
    // A scroll view pans an axis whose content is larger than itself (or that always bounces).
    let pans = s.isScrollEnabled && s.isUserInteractionEnabled
    return [
      Double(s.contentOffset.x + inset.left), Double(s.contentOffset.y + inset.top), Double(rangeX), Double(rangeY),
      pans && (rangeX > 0 || s.alwaysBounceHorizontal) ? 1 : 0, pans && (rangeY > 0 || s.alwaysBounceVertical) ? 1 : 0,
    ]
  }

  func scrollTo(view: any HybridViewSpec, x: Double, y: Double, beyond: Bool) throws -> Bool {
    guard let s = scrollView(view) else { return false }
    s.layoutIfNeeded()
    let inset = s.adjustedContentInset
    let maxX = max(0, s.contentSize.width + inset.left + inset.right - s.bounds.width)
    let maxY = max(0, s.contentSize.height + inset.top + inset.bottom - s.bounds.height)
    // `contentOffset` set by hand is not clamped by UIKit: clamp as a finger's scroll ends.
    let to = beyond
      ? CGPoint(x: x - inset.left, y: y - inset.top)
      : CGPoint(x: min(max(0, x), maxX) - inset.left, y: min(max(0, y), maxY) - inset.top)
    s.setContentOffset(to, animated: false)
    s.layoutIfNeeded()
    return true
  }

  func scrollAnimated(view: any HybridViewSpec, x: Double, y: Double) throws -> Bool {
    guard let s = scrollView(view) else { return false }
    s.layoutIfNeeded()
    let inset = s.adjustedContentInset
    s.setContentOffset(CGPoint(x: x - inset.left, y: y - inset.top), animated: true)
    return true
  }

  /// nucss's view class keeps the mode in an Objective-C property (`CssUIView.cssHitMode`): this package
  /// doesn't link nucss's module.
  func setHitMode(view: any HybridViewSpec, mode: Double) throws -> Bool {
    guard let v = (view as? any NitroUIRenderer.View)?.view,
      v.responds(to: NSSelectorFromString("setCssHitMode:"))
    else { return false }
    v.setValue(NSNumber(value: UInt8(mode)), forKey: "cssHitMode")
    return true
  }

  func addColorAppearanceTrait(view: any HybridViewSpec) throws -> Bool {
    guard #available(iOS 17.0, *), let v = (view as? any NitroUIRenderer.View)?.view else { return false }
    v.traitOverrides[ProbeAppearanceTrait.self] = 1
    v.updateTraitsIfNeeded()
    return true
  }

  func accessibility(view: any HybridViewSpec) throws -> String {
    guard let v = (view as? any NitroUIRenderer.View)?.view else { return "null" }
    let t = v.accessibilityTraits
    var traits: [String] = []
    if t.contains(.adjustable) { traits.append("adjustable") }
    if t.contains(.button) { traits.append("button") }
    if t.contains(.header) { traits.append("header") }
    if t.contains(.image) { traits.append("image") }
    if t.contains(.link) { traits.append("link") }
    if t.contains(.notEnabled) { traits.append("notEnabled") }
    if t.contains(.searchField) { traits.append("searchField") }
    if t.contains(.selected) { traits.append("selected") }
    if t.contains(.staticText) { traits.append("staticText") }
    if t.contains(.summaryElement) { traits.append("summaryElement") }
    if t.contains(.tabBar) { traits.append("tabBar") }
    if t.contains(.updatesFrequently) { traits.append("updatesFrequently") }
    let container: String
    switch v.accessibilityContainerType {
    case .none: container = "none"
    case .dataTable: container = "dataTable"
    case .list: container = "list"
    case .landmark: container = "landmark"
    case .semanticGroup: container = "semanticGroup"
    @unknown default: container = "unknown"
    }
    func hasFirstResponder(_ root: UIView) -> Bool {
      if root.isFirstResponder { return true }
      for sub in root.subviews { if hasFirstResponder(sub) { return true } }
      return false
    }
    let json: [String: Any] = [
      "platform": "ios",
      "isElement": v.isAccessibilityElement,
      "label": v.accessibilityLabel ?? NSNull(),
      "hint": v.accessibilityHint ?? NSNull(),
      "value": v.accessibilityValue ?? NSNull(),
      "traits": traits,
      "rawTraits": String(t.rawValue),
      "elementsHidden": v.accessibilityElementsHidden,
      "viewIsModal": v.accessibilityViewIsModal,
      "containerType": container,
      "isUserInteractionEnabled": v.isUserInteractionEnabled,
      "hasFirstResponder": hasFirstResponder(v),
      "frame": rect(v.frame),
      "viewAddress": String(describing: Unmanaged.passUnretained(v).toOpaque()),
      "lastAnnouncement": lastAnnouncements.object(forKey: v) ?? NSNull(),
    ]
    let data = try JSONSerialization.data(withJSONObject: json, options: [.sortedKeys])
    return String(decoding: data, as: UTF8.self)
  }
}

/// A trait of no colour of the painter's that UIKit counts as one that changes how colours look.
@available(iOS 17.0, *)
private struct ProbeAppearanceTrait: UITraitDefinition {
  static let defaultValue = 0
  static let affectsColorAppearance = true
}

/// A colour as sRGB components and alpha (extended range: Display P3 colours keep values outside 0…1), with the
/// space it was in.
private func color(_ c: CGColor?) -> Any {
  guard let c else { return NSNull() }
  let srgb = CGColorSpace(name: CGColorSpace.extendedSRGB)!
  let converted = c.converted(to: srgb, intent: .defaultIntent, options: nil) ?? c
  let comps = converted.components ?? []
  let rgba: [Double] =
    comps.count >= 4
    ? comps.prefix(4).map { Double($0) }
    : comps.count == 2 ? [Double(comps[0]), Double(comps[0]), Double(comps[0]), Double(comps[1])] : []
  return ["rgba": rgba, "space": (c.colorSpace?.name as String?) ?? "?"]
}

private func matrix(_ t: CATransform3D) -> [Double] {
  [
    t.m11, t.m12, t.m13, t.m14, t.m21, t.m22, t.m23, t.m24,
    t.m31, t.m32, t.m33, t.m34, t.m41, t.m42, t.m43, t.m44,
  ].map { Double($0) }
}

private func rect(_ r: CGRect) -> [Double] {
  [r.origin.x, r.origin.y, r.size.width, r.size.height].map { Double($0) }
}

/// One layer's values, and its sublayers (only the ones nucss's painter named `css.*`, and their own).
private func describe(layer l: CALayer, deep: Bool) -> [String: Any] {
  var out: [String: Any] = [
    "class": String(describing: type(of: l)),
    "frame": rect(l.frame),
    "opacity": Double(l.opacity),
    "hidden": l.isHidden,
    "background": color(l.backgroundColor),
    "cornerRadius": Double(l.cornerRadius),
    "maskedCorners": Int(l.maskedCorners.rawValue),
    "borderWidth": Double(l.borderWidth),
    "borderColor": color(l.borderColor),
    "shadow": [
      "color": color(l.shadowColor),
      "opacity": Double(l.shadowOpacity),
      "radius": Double(l.shadowRadius),
      "offset": [Double(l.shadowOffset.width), Double(l.shadowOffset.height)],
    ],
    "transform": matrix(l.transform),
    "anchor": [Double(l.anchorPoint.x), Double(l.anchorPoint.y)],
    "masksToBounds": l.masksToBounds,
  ]
  if let name = l.name { out["name"] = name }
  // What Core Animation plays on the layer now: the keys of its animations, and the values on screen at this moment
  // (the presentation layer's).
  if let keys = l.animationKeys(), !keys.isEmpty {
    out["animations"] = keys.sorted()
    if let shown = l.presentation() {
      out["shown"] = ["opacity": Double(shown.opacity), "transform": matrix(shown.transform)]
    }
  }
  // Which layer object it is: the same address after a change means the layer was kept, not made again.
  out["address"] = String(describing: Unmanaged.passUnretained(l).toOpaque())
  if let p = l.shadowPath { out["shadowPathBounds"] = rect(p.boundingBoxOfPath) }
  if let s = l as? CAShapeLayer {
    out["fill"] = color(s.fillColor)
    out["stroke"] = color(s.strokeColor)
    out["lineWidth"] = Double(s.lineWidth)
    if let path = s.path {
      out["pathBounds"] = rect(path.boundingBoxOfPath)
      // Whether the path fills its corners: a rectangle does, a rounded one doesn't (top-left, top-right,
      // bottom-right, bottom-left, half a point in).
      let b = path.boundingBoxOfPath
      out["pathCorners"] = [
        CGPoint(x: b.minX + 0.5, y: b.minY + 0.5), CGPoint(x: b.maxX - 0.5, y: b.minY + 0.5),
        CGPoint(x: b.maxX - 0.5, y: b.maxY - 0.5), CGPoint(x: b.minX + 0.5, y: b.maxY - 0.5),
      ].map { path.contains($0) }
    }
  }
  if let g = l as? CAGradientLayer {
    out["colors"] = (g.colors ?? []).map { color(($0 as! CGColor)) }
    out["locations"] = (g.locations ?? []).map { $0.doubleValue }
    out["start"] = [Double(g.startPoint.x), Double(g.startPoint.y)]
    out["end"] = [Double(g.endPoint.x), Double(g.endPoint.y)]
  }
  if let mask = l.mask { out["mask"] = describe(layer: mask, deep: false) }
  let painted = (l.sublayers ?? []).filter { deep || ($0.name ?? "").hasPrefix("css.") }
  if !painted.isEmpty { out["layers"] = painted.map { describe(layer: $0, deep: true) } }
  return out
}

/// A label's attributed text by range of equal attributes: where a text's runs (nested texts) show.
private func textRuns(_ label: UILabel) -> [[String: Any]] {
  guard let text = label.attributedText, text.length > 0 else { return [] }
  var out: [[String: Any]] = []
  text.enumerateAttributes(in: NSRange(location: 0, length: text.length)) { attributes, range, _ in
    var run: [String: Any] = ["start": range.location, "end": range.location + range.length]
    if let font = attributes[.font] as? UIFont {
      let traits = font.fontDescriptor.object(forKey: .traits) as? [UIFontDescriptor.TraitKey: Any]
      run["pointSize"] = Double(font.pointSize)
      run["weight"] = (traits?[.weight] as? NSNumber)?.doubleValue ?? 0
      run["italic"] = font.fontDescriptor.symbolicTraits.contains(.traitItalic)
      run["family"] = font.familyName
    }
    if let c = attributes[.foregroundColor] as? UIColor { run["color"] = color(c.cgColor) }
    if let c = attributes[.backgroundColor] as? UIColor { run["background"] = color(c.cgColor) }
    if let u = attributes[.underlineStyle] as? Int, u != 0 { run["underline"] = true }
    if let u = attributes[.strikethroughStyle] as? Int, u != 0 { run["strike"] = true }
    if let c = attributes[.underlineColor] as? UIColor { run["underlineColor"] = color(c.cgColor) }
    if let k = attributes[.kern] as? NSNumber { run["kern"] = k.doubleValue }
    out.append(run)
  }
  return out
}

private func describe(_ v: UIView) -> [String: Any] {
  var out: [String: Any] = [
    "class": String(describing: type(of: v)),
    // `frame` is the box around the transformed view; `bounds` and `center` are the view's own.
    "frame": rect(v.frame),
    "bounds": rect(v.bounds),
    "center": [Double(v.center.x), Double(v.center.y)],
    "alpha": Double(v.alpha),
    "clipsToBounds": v.clipsToBounds,
    "layer": describe(layer: v.layer, deep: false),
  ]
  if let bg = v.backgroundColor { out["backgroundColor"] = color(bg.cgColor) }
  if let grs = v.gestureRecognizers, !grs.isEmpty {
    out["gestureRecognizers"] = grs.map { String(describing: type(of: $0)) }
  }
  if let label = v as? UILabel {
    let font = label.font!
    let traits = font.fontDescriptor.object(forKey: .traits) as? [UIFontDescriptor.TraitKey: Any]
    let paraDir =
      (label.attributedText?.length ?? 0) > 0
      ? ((label.attributedText?.attribute(.paragraphStyle, at: 0, effectiveRange: nil) as? NSParagraphStyle)?
        .baseWritingDirection.rawValue ?? NSWritingDirection.natural.rawValue)
      : NSWritingDirection.natural.rawValue
    out["text"] = [
      "string": label.text ?? "",
      "pointSize": Double(font.pointSize),
      "weight": (traits?[.weight] as? NSNumber)?.doubleValue ?? 0,
      "italic": font.fontDescriptor.symbolicTraits.contains(.traitItalic),
      "family": font.familyName,
      "color": color(label.textColor.cgColor),
      "alignment": label.textAlignment.rawValue,
      "baseWritingDirection": paraDir,
      "semanticContentAttribute": label.semanticContentAttribute.rawValue,
      "lines": label.numberOfLines,
      "runs": textRuns(label),
    ]
  }
  // The subviews NitroUI made for the children (a scroll view's content view among them).
  let children = v.subviews.filter { !($0 is UIImageView && $0.superview is UIScrollView) }
  if !children.isEmpty { out["children"] = children.map(describe) }
  return out
}

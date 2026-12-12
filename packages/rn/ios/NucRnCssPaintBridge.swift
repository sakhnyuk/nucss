// Objective-C bridge connecting React Native Fabric `CssViewComponentView` to the shared
// NitroUI-free iOS `CssPaint` and `CssMotion` layers synced from `native/paint/ios/`.

public import Foundation
internal import QuartzCore
public import UIKit

@objc(NucRnCssPaintBridge)
@objcMembers
@MainActor
public final class NucRnCssPaintBridge: NSObject {
    private static var hostConfigured = false

    private static let handlesHitModeSelector = NSSelectorFromString("nucCssHandlesHitMode")

    /// All visual/box/effect/transform/visibility/hit/stack style IDs that `CssView` can paint,
    /// prebuilt as `.null` reset records for `prepareForRecycle` (e.g. `FlashList` view reuse).
    private static let resetNullRecords: [CssPaint.StyleRecord] = {
        var ids: [UInt16] = [
            CssPaint.SID.backgroundColor,
            CssPaint.SID.overflow,
            CssPaint.SID.overflowY,
            CssPaint.SID.cornerShape,
            CssPaint.SID.boxShadow,
            CssPaint.SID.backgroundImage,
            CssPaint.SID.outlineWidth,
            CssPaint.SID.outlineStyle,
            CssPaint.SID.outlineColor,
            CssPaint.SID.outlineOffset,
            CssPaint.SID.clipPath,
            CssPaint.SID.maskImage,
            CssPaint.SID.opacity,
            CssPaint.SID.filter,
            CssPaint.SID.backdropFilter,
            CssPaint.SID.mixBlendMode,
            CssPaint.SID.colorScheme,
            CssPaint.SID.transform,
            CssPaint.SID.translate,
            CssPaint.SID.rotate,
            CssPaint.SID.scale,
            CssPaint.SID.transformOrigin,
            CssPaint.SID.perspective,
            CssPaint.SID.perspectiveOrigin,
            CssPaint.SID.backfaceVisibility,
            CssPaint.SID.transformStyle,
            CssPaint.SID.visibility,
            CssPaint.SID.hit,
            CssPaint.SID.stack,
            CssPaint.SID.direction,
            CssPaint.SID.objectFit,
            CssPaint.SID.objectPosition,
        ]
        for r in [
            CssPaint.SID.borderWidth,
            CssPaint.SID.borderColor,
            CssPaint.SID.borderRadius,
            CssPaint.SID.borderStyle,
        ] {
            ids.append(contentsOf: r)
        }
        return ids.map { CssPaint.StyleRecord(id: $0, value: .null) }
    }()

    /// Styles whose in-flight Core Animation transitions must be explicitly cancelled on recycle.
    private static let cancellableTransitionStyles: [UInt16] = [
        CssPaint.SID.opacity,
        CssPaint.SID.backgroundColor,
        CssPaint.SID.outlineColor,
        CssPaint.SID.outlineWidth,
        CssPaint.SID.outlineOffset,
        CssPaint.SID.borderColor.lowerBound,
        CssPaint.SID.borderRadius.lowerBound,
        CssPaint.SID.boxShadow,
        CssPaint.SID.clipPath,
        CssPaint.SID.filter,
        CssPaint.SID.backdropFilter,
        CssPaint.SID.transform,
        CssPaint.SID.translate,
        CssPaint.SID.rotate,
        CssPaint.SID.scale,
        CssPaint.SID.transformOrigin,
        CssPaint.SID.perspective,
        CssPaint.SID.perspectiveOrigin,
    ]

    /// Installs React Native host hooks on `CssPaint.Host` once.
    @objc public static func configureHost() {
        guard !hostConfigured else { return }
        hostConfigured = true

        CssPaint.Host.onCssHiddenChanged = { view, hidden in
            view.accessibilityElementsHidden = hidden
        }

        CssPaint.Host.onHitBlockChanged = { view, blocked in
            // `CssViewComponentView` handles 2-bit `cssHitMode` directly in `hitTest:withEvent:`
            // so `pointer-events: box-none` and RN `pointerEvents` never conflict on
            // `isUserInteractionEnabled`.
            if view is CssHitTarget || view.responds(to: handlesHitModeSelector) {
                return
            }
            view.isUserInteractionEnabled = !blocked
        }

        CssPaint.Host.onFontsChanged = {
            // Reserved for `@font-face` text re-measurement in `rn-full-s2`.
        }
    }

    /// Applies an encoded `css-paint` wire batch to `view` and returns the resolved `-nuc-hit`
    /// bitmask (`CssHit.notSelf = 1`, `CssHit.notSubtree = 2`).
    @objc public static func applyPaint(
        _ view: UIView,
        bytes: UnsafePointer<UInt8>,
        length: Int
    ) -> UInt8 {
        guard length > 0 else {
            return UInt8(truncatingIfNeeded: CssPaint.ViewPaint.existing(view)?.hit ?? 0)
        }
        configureHost()
        let buffer = UnsafeRawBufferPointer(start: bytes, count: length)
        let paint = CssPaint.applyAndReturn(records: buffer, to: view)
        return UInt8(truncatingIfNeeded: paint?.hit ?? 0)
    }

    /// Synchronizes the complete set of active React Native inline visual properties onto `view`'s
    /// single `CssPaint` painter (`ViewPaint.setInline`) from an encoded `css-paint` wire snapshot.
    /// Properties absent from `bytes` that were previously set inline are automatically cleared.
    @objc public static func setInlineBytes(
        _ view: UIView,
        bytes: UnsafePointer<UInt8>?,
        length: Int
    ) {
        configureHost()
        var nextMap: [UInt16: CssPaint.StyleValue] = [:]
        if let bytes, length > 0 {
            let buffer = UnsafeRawBufferPointer(start: bytes, count: length)
            let records = CssPaint.readRecords(buffer).records
            nextMap.reserveCapacity(records.count)
            for r in records {
                nextMap[r.id] = r.value
            }
        }
        guard !nextMap.isEmpty || CssPaint.ViewPaint.existing(view)?.inline.isEmpty == false else {
            return
        }
        let paint = CssPaint.ViewPaint.of(view)
        var changes: [(UInt16, CssPaint.StyleValue?)] = []
        changes.reserveCapacity(paint.inline.count + nextMap.count)
        for id in paint.inline.keys where nextMap[id] == nil {
            changes.append((id, nil))
        }
        for (id, value) in nextMap {
            changes.append((id, value))
        }
        paint.setInline(changes, view: view)
    }

    /// Applies an encoded `css-motion` wire batch (`Transition`, `Cancel`, `Animations`) to `view`.
    /// Must be called immediately BEFORE `applyPaint` for the same state revision so announced
    /// transitions capture the on-screen presentation values before the paint batch mutates model layers.
    @objc public static func applyMotion(
        _ view: UIView,
        bytes: UnsafePointer<UInt8>,
        length: Int
    ) {
        guard length > 0 else { return }
        configureHost()
        let buffer = UnsafeRawBufferPointer(start: bytes, count: length)
        CssPaint.motion(records: buffer, to: view)
    }

    /// Re-draws size-dependent paint (borders, radii, shadows, gradients, masks, transform origin)
    /// when `view.bounds.size` changes.
    @objc public static func resized(_ view: UIView) {
        CssPaint.resized(view)
    }

    /// Re-asserts `CssPaint`'s authoritative host-layer properties (`backgroundColor`,
    /// `clipsToBounds`, `alpha`, `transform`) after `[super updateProps:]` /
    /// `[super updateLayoutMetrics:]` without touching `animationsDirty` or starting transitions.
    @objc public static func reconcileHostLayer(_ view: UIView) {
        CssPaint.ViewPaint.existing(view)?.reconcileHostLayer(view)
    }

    /// Ensures `CssPaint` decoration sublayers (outer shadows, background, gradients, borders,
    /// inset shadows) remain below newly mounted child subviews when Fabric calls
    /// `insertSubview:atIndex:0`.
    @objc public static func orderDecorations(_ view: UIView) {
        CssPaint.ViewPaint.existing(view)?.box?.orderDecorations(view)
    }

    /// Re-resolves dynamic colors and shadows on iOS 16 trait changes (iOS 17+ self-observes).
    @objc public static func traitsChanged(_ view: UIView) {
        CssPaint.traitsChanged(view)
    }

    /// Cumulative count of painted views resized since launch (active when `-NucRnMotionStats YES`
    /// or `-NitroCssMotionStats YES` is set).
    @objc public static func motionStatsResized() -> Int {
        MotionStats.resized
    }

    /// Cumulative count of background/mask layer redraws since launch (active when
    /// `-NucRnMotionStats YES` or `-NitroCssMotionStats YES` is set).
    @objc public static func motionStatsRedrawn() -> Int {
        MotionStats.redrawn
    }

    /// Fully clears all `CssPaint` layers, masks, transforms, hit/visibility state, and in-flight
    /// transitions/keyframes on `view` so recycled component views (e.g. `FlashList`) start clean.
    @objc public static func reset(_ view: UIView) {
        guard let paint = CssPaint.ViewPaint.existing(view) else { return }

        // 1. Stop every running keyframe animation and detach WindowWatch / delegates.
        CssPaint.KeyframeRunner.removeAll(view, paint: paint)
        paint.motion([.animations([])], view: view)

        // 2. Cancel every running transition (individual transforms, box shapes, effects, colors).
        CssPaint.TransitionRunner.stopComponents(view.layer)
        for style in cancellableTransitionStyles {
            CssPaint.TransitionRunner.cancel(style, view: view, paint: paint)
            paint.cancelTransition(style, view: view)
        }
        view.layer.removeAllAnimations()

        // 3. Clear inline / `!important` cascade tracking before synchronously resetting every
        // painted CSS property to `.null` so BoxPainter / Shadows / Outline / Concealment /
        // ViewTransform restore the view's baseline layer state and remove all auxiliary sublayers
        // and masks. `ViewPaint.apply` also flushes `buildAnimations` for the empty animation list
        // in its `defer` block.
        paint.clearInline()
        UIView.performWithoutAnimation {
            _ = paint.apply(resetNullRecords, to: view)
        }
        view.layer.removeAllAnimations()
    }
}

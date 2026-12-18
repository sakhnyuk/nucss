// Platform-neutral host contracts for the iOS CSS painter and motion layer.
// Both NitroUI (`@nucss/nitro-ui`) and React Native (`@nucss/rn`) compile the same `native/paint/ios/` sources and
// supply their own bridge callbacks via `CssPaint.Host` and `CssImageLoader`.

internal import UIKit

/// Platform-neutral asynchronous image loader for stylesheet `url()` entries.
/// Conforming types are reference types so re-registering the same loader at an index can be detected as a no-op
/// (wrappers over external loader handles override `isSameLoader(as:)`).
protocol CssImageLoader: AnyObject {
    func loadImage(_ completion: @escaping @Sendable (UIImage?, String?) -> Void)
    func isSameLoader(as other: any CssImageLoader) -> Bool
}

extension CssImageLoader {
    func isSameLoader(as other: any CssImageLoader) -> Bool { self === other }
}

/// Optional direct-field storage for a view's `ViewPaint`, avoiding `objc_getAssociatedObject` lookups on the hot path.
@MainActor
protocol CssPaintView: AnyObject {
    var viewPaint: CssPaint.ViewPaint? { get set }
}

extension CssPaint {
    /// Host integration hooks for embedding runtimes (NitroUI or React Native).
    /// Every hook is optional with a safe standalone default so `native/paint/ios` compiles and runs without a host.
    @MainActor
    enum Host {
        /// Notifies host accessibility when CSS `visibility: hidden` changes on `view`.
        static var onCssHiddenChanged: ((UIView, Bool) -> Void)?

        /// Coordinates `isUserInteractionEnabled` for views that do not conform to `CssHitTarget`.
        /// When `nil`, `ViewPaint` saves and restores `view.isUserInteractionEnabled` directly.
        /// Hosts that coordinate `-nuc-hit` with other blockers (such as `inert`, `disabled`, or RN `pointerEvents`)
        /// should set this hook so interleaved updates never restore a stale `isUserInteractionEnabled`.
        static var onHitBlockChanged: ((UIView, Bool) -> Void)?

        /// Called when `@font-face` rules or registered font bytes change so texts can be re-measured.
        static var onFontsChanged: (() -> Void)?
    }
}

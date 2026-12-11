// The order of a parent's views: the engine sends each child of a parent whose children are out of
// tree order its rank among them (`-nuc-stack`, 0 the bottom one; crates/nucss-engine/src/stacking.rs).
// UIKit draws subviews and hit-tests them in the same order, so moving a subview orders both; `zPosition`
// would order the drawing only.
//
// Subviews move relative to each other only: the view's own layers (its background, shadows: `BoxStyle`,
// `Shadows`) sit below every subview, and `sendSubviewToBack` would put a subview under them. NitroUI inserts
// a new view by its siblings' places (`insertSubview(_:belowSubview:)`); the engine then sends the parent's
// ranks again and the order is made again here, in the same layout pass, before the frame is drawn.

internal import UIKit

@MainActor
enum Stacking {
    /// Orders `parent`'s ranked subviews by their ranks; the others stay where they are.
    static func order(_ parent: UIView) {
        var ranked: [(view: UIView, rank: Int32)] = []
        for v in parent.subviews {
            if let rank = CssPaint.ViewPaint.existing(v)?.stackRank { ranked.append((v, rank)) }
        }
        guard ranked.count > 1 else { return }
        // Stable: equal ranks (only while a batch is half applied) keep their order.
        let wanted = ranked.enumerated().sorted { a, b in
            a.element.rank != b.element.rank ? a.element.rank < b.element.rank : a.offset < b.offset
        }.map(\.element.view)
        if zip(ranked, wanted).allSatisfy({ $0.view === $1 }) { return }
        for i in 1..<wanted.count {
            parent.insertSubview(wanted[i], aboveSubview: wanted[i - 1])
        }
    }
}

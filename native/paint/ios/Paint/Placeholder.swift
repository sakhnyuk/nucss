// `::placeholder` of a text field (the engine's style 194, a record of the part's own styles): NitroUI's `TextInput`
// is a `UITextField` (single line) or a `UITextView` with a label of its own for the placeholder (multiline). Only
// what the part's rules declare: the platform's placeholder color and font otherwise.
//
// - Single line: `attributedPlaceholder` with the color (times `opacity`), the font and `letter-spacing`, set again
//   when NitroUI sets the placeholder (the engine's `text_changed`).
// - Multiline: NitroUI's placeholder label (the text view's `UILabel` subview: NitroUI has no prop for it, a gap in
//   docs/internals/NITRO-UI.md) gets the color; NitroUI gives it the text view's font at every layout, so the font isn't
//   applied there (reported).

internal import UIKit

extension CssPaint {
    @MainActor
    final class PlaceholderStyle {
        private var records: [StyleRecord] = []

        func set(_ value: StyleValue, view: UIView) {
            if case .records(let r) = value { records = r } else { records = [] }
            apply(view)
        }

        func apply(_ view: UIView) {
            var spec = TextSpec()
            var color: UIColor?
            var opacity: CGFloat?
            for r in records {
                switch r.id {
                case SID.color: color = ColorRoles.color(r.value)
                case SID.opacity: if case .number(let n) = r.value { opacity = CGFloat(min(max(n, 0), 1)) }
                default: _ = spec.set(r.id, r.value)
                }
            }
            let ink: UIColor? = (color != nil || opacity != nil)
                ? { () -> UIColor in
                    let c = color ?? .placeholderText
                    guard let opacity else { return c }
                    return UIColor { traits in
                        let r = c.resolvedColor(with: traits)
                        return r.withAlphaComponent(r.cgColor.alpha * opacity)
                    }
                }()
                : nil
            if let field = view as? UITextField {
                let text = field.attributedPlaceholder?.string ?? field.placeholder ?? ""
                var attrs: [NSAttributedString.Key: Any] = [:]
                if let ink { attrs[.foregroundColor] = ink }
                let base = field.font ?? .systemFont(ofSize: 17)
                let font = spec.font(base: base, category: field.traitCollection.preferredContentSizeCategory)
                if font != base { attrs[.font] = font }
                if let kern = TextSpec.points(spec.letterSpacing, font: font) { attrs[.kern] = kern }
                if attrs.isEmpty {
                    if field.attributedPlaceholder?.length ?? 0 > 0, field.placeholder != text { field.placeholder = text }
                } else {
                    let shown = NSAttributedString(string: text, attributes: attrs)
                    if field.attributedPlaceholder != shown { field.attributedPlaceholder = shown }
                }
            } else if let textView = view as? UITextView,
                      let label = textView.subviews.first(where: { $0 is UILabel }) as? UILabel {
                if label.textColor != (ink ?? .placeholderText) { label.textColor = ink ?? .placeholderText }
                if records.contains(where: { $0.id != SID.color && $0.id != SID.opacity }) {
                    CssPaint.report("::placeholder of a multiline TextInput takes color and opacity; its font is the field's")
                }
            }
        }
    }
}

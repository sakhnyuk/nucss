// Pure-Swift cascade state machine resolving coexistence between inline React Native visual
// properties and CSS paint batches (including `!important` CSS overrides) on a single `CssPaint`
// painter (`ViewPaint`). Zero UIKit dependencies so macOS `swift test` covers every edge case.

extension CssPaint {
    struct InlineCascade {
        private(set) var values: [UInt16: StyleValue] = [:]
        private(set) var importantOverridden: Set<UInt16> = []

        var isEmpty: Bool { values.isEmpty && importantOverridden.isEmpty }

        /// Filters and rewrites a CSS paint batch against active inline values:
        /// - No inline value for `id`: record passes through unchanged.
        /// - Inline value exists AND `r.value != .null` (`!important` CSS won over inline):
        ///   records `importantOverridden.insert(id)` and lets the CSS record paint.
        /// - Inline value exists AND `r.value == .null` (normal CSS yielded to inline, or a prior
        ///   `!important` rule was removed): if `importantOverridden.remove(id) != nil`, emits the
        ///   preserved inline value so it returns immediately; otherwise drops `.null` so the
        ///   inline value remains painted.
        mutating func filterCssBatch(_ records: [StyleRecord]) -> [StyleRecord] {
            guard !values.isEmpty else {
                importantOverridden.removeAll(keepingCapacity: true)
                return records
            }
            var out: [StyleRecord] = []
            out.reserveCapacity(records.count)
            for r in records {
                guard let inlineVal = values[r.id] else {
                    importantOverridden.remove(r.id)
                    out.append(r)
                    continue
                }
                if r.value != .null {
                    importantOverridden.insert(r.id)
                    out.append(r)
                } else if importantOverridden.remove(r.id) != nil {
                    out.append(StyleRecord(id: r.id, value: inlineVal))
                }
            }
            return out
        }

        /// Applies inline prop changes (`value != nil` sets/updates; `value == nil` removes) and
        /// returns the exact `StyleRecord` delta to paint immediately.
        /// - While an `!important` CSS rule owns `id`, updates to `values[id]` are stored without
        ///   overwriting the painted `!important` value, and removing the inline prop does not
        ///   emit `.null` (leaving the active `!important` CSS painted).
        mutating func applyInlineChanges(_ changes: [(UInt16, StyleValue?)]) -> [StyleRecord] {
            var records: [StyleRecord] = []
            for (id, value) in changes {
                if let value {
                    if values[id] == value { continue }
                    values[id] = value
                    if !importantOverridden.contains(id) {
                        records.append(StyleRecord(id: id, value: value))
                    }
                } else if values.removeValue(forKey: id) != nil {
                    let wasImportant = importantOverridden.remove(id) != nil
                    if !wasImportant {
                        records.append(StyleRecord(id: id, value: .null))
                    }
                }
            }
            return records
        }

        /// Clears all inline values and `!important` override tracking (used on reset / recycle).
        mutating func clear() {
            values.removeAll(keepingCapacity: false)
            importantOverridden.removeAll(keepingCapacity: false)
        }
    }
}

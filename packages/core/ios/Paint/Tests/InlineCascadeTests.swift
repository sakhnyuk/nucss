// Tests for `CssPaint.InlineCascade`: single-painter coexistence of React Native inline visual
// props and CSS paint batches, covering all BL-1 scenarios (a, b, c, d), `!important` overrides,
// removal of `!important` (restoring inline), inline removal under `!important`, and `clear`.

#if CSS_PAINT_TESTS
import Testing
@testable import NitroCss

private typealias SID = CssPaint.SID
private typealias SV = CssPaint.StyleValue
private typealias Rec = CssPaint.StyleRecord

private let red = SV.rgba(r: 255, g: 0, b: 0, a: 255)
private let blue = SV.rgba(r: 0, g: 0, b: 255, a: 255)
private let green = SV.rgba(r: 0, g: 255, b: 0, a: 255)
private let yellow = SV.rgba(r: 255, g: 255, b: 0, a: 255)

@Suite("InlineCascade BL-1 & !important")
struct InlineCascadeTests {
    @Test func scenarioA_addingInlineBgOverCssBgDropsCssNull() {
        var c = CssPaint.InlineCascade()
        // Initial CSS paints blue bg.
        let r0 = c.filterCssBatch([Rec(id: SID.backgroundColor, value: blue)])
        #expect(r0 == [Rec(id: SID.backgroundColor, value: blue)])

        // User adds inline red bg -> paints red immediately.
        let inlineDelta = c.applyInlineChanges([(SID.backgroundColor, red)])
        #expect(inlineDelta == [Rec(id: SID.backgroundColor, value: red)])

        // Rust filters normal CSS bg and sends `.null` in the snapshot -> MUST be dropped so red stays!
        let r1 = c.filterCssBatch([Rec(id: SID.backgroundColor, value: .null)])
        #expect(r1.isEmpty)
    }

    @Test func scenarioB_changingInlineColorRedToBluePaintsBlueDirectly() {
        var c = CssPaint.InlineCascade()
        let d1 = c.applyInlineChanges([(SID.backgroundColor, red)])
        #expect(d1 == [Rec(id: SID.backgroundColor, value: red)])
        // Identical value is a no-op.
        #expect(c.applyInlineChanges([(SID.backgroundColor, red)]).isEmpty)
        // Changing red -> blue paints blue directly.
        let d2 = c.applyInlineChanges([(SID.backgroundColor, blue)])
        #expect(d2 == [Rec(id: SID.backgroundColor, value: blue)])
        #expect(c.values[SID.backgroundColor] == blue)
    }

    @Test func scenarioC_inlineBorderAndRadiusCoexistWithCssShadow() {
        var c = CssPaint.InlineCascade()
        let borderChanges: [(UInt16, SV?)] = [
            (SID.borderWidth.lowerBound, .number(2)),
            (SID.borderColor.lowerBound, green),
            (SID.borderRadius.lowerBound, .number(8)),
        ]
        let inlineDelta = c.applyInlineChanges(borderChanges)
        #expect(inlineDelta.count == 3)

        // CSS batch carries shadow + `.null` for inline-suppressed borderWidth/radius.
        let shadow = SV.shadows([CssPaint.Shadow(x: 0, y: 2, blur: 6, spread: 0, inset: false, color: blue)])
        let cssOut = c.filterCssBatch([
            Rec(id: SID.borderWidth.lowerBound, value: .null),
            Rec(id: SID.borderRadius.lowerBound, value: .null),
            Rec(id: SID.boxShadow, value: shadow),
        ])
        // Border/radius `.null` dropped; CSS shadow passes through intact.
        #expect(cssOut == [Rec(id: SID.boxShadow, value: shadow)])
    }

    @Test func scenarioD_removingInlineBgEmitsNullAndAllowsCssBgReturn() {
        var c = CssPaint.InlineCascade()
        _ = c.applyInlineChanges([(SID.backgroundColor, red)])

        // User removes inline bg while CSS box remains -> emits `.null` immediately to clear red.
        let removeDelta = c.applyInlineChanges([(SID.backgroundColor, nil)])
        #expect(removeDelta == [Rec(id: SID.backgroundColor, value: .null)])
        #expect(c.values[SID.backgroundColor] == nil)

        // Follow-up CSS batch brings CSS blue bg back -> passes through!
        let cssOut = c.filterCssBatch([Rec(id: SID.backgroundColor, value: blue)])
        #expect(cssOut == [Rec(id: SID.backgroundColor, value: blue)])
    }

    @Test func importantCssOverridesInlineAndRestoresInlineWhenRemoved() {
        var c = CssPaint.InlineCascade()
        // 1. Inline red bg active.
        #expect(c.applyInlineChanges([(SID.backgroundColor, red)]) == [Rec(id: SID.backgroundColor, value: red)])

        // 2. `!important` CSS green bg arrives (non-null while inline active) -> paints green!
        let impOut = c.filterCssBatch([Rec(id: SID.backgroundColor, value: green)])
        #expect(impOut == [Rec(id: SID.backgroundColor, value: green)])
        #expect(c.importantOverridden.contains(SID.backgroundColor))

        // 3. While `!important` is active, inline changes red -> yellow: stored, NOT painted over green!
        let mutedDelta = c.applyInlineChanges([(SID.backgroundColor, yellow)])
        #expect(mutedDelta.isEmpty)
        #expect(c.values[SID.backgroundColor] == yellow)

        // 4. `!important` CSS is removed -> Rust sends `.null` -> MUST restore inline yellow!
        let restoreOut = c.filterCssBatch([Rec(id: SID.backgroundColor, value: .null)])
        #expect(restoreOut == [Rec(id: SID.backgroundColor, value: yellow)])
        #expect(!c.importantOverridden.contains(SID.backgroundColor))

        // 5. Subsequent `.null` from normal CSS while inline yellow stays -> dropped.
        #expect(c.filterCssBatch([Rec(id: SID.backgroundColor, value: .null)]).isEmpty)
    }

    @Test func removingInlineWhileImportantActivePreservesImportantCss() {
        var c = CssPaint.InlineCascade()
        _ = c.applyInlineChanges([(SID.backgroundColor, red)])
        _ = c.filterCssBatch([Rec(id: SID.backgroundColor, value: green)])
        #expect(c.importantOverridden.contains(SID.backgroundColor))

        // Removing inline prop while `!important` green is active must NOT emit `.null`!
        let removeDelta = c.applyInlineChanges([(SID.backgroundColor, nil)])
        #expect(removeDelta.isEmpty)
        #expect(c.values.isEmpty)
        #expect(c.importantOverridden.isEmpty)
    }

    @Test func clearResetsInlineAndImportantStateForRecycle() {
        var c = CssPaint.InlineCascade()
        _ = c.applyInlineChanges([(SID.backgroundColor, red), (SID.opacity, .number(0.5))])
        _ = c.filterCssBatch([Rec(id: SID.backgroundColor, value: green)])
        #expect(!c.isEmpty)

        c.clear()
        #expect(c.isEmpty)
        #expect(c.values.isEmpty)
        #expect(c.importantOverridden.isEmpty)
        // After clear, `.null` passes through cleanly during reset/next mount.
        let resetOut = c.filterCssBatch([Rec(id: SID.backgroundColor, value: .null)])
        #expect(resetOut == [Rec(id: SID.backgroundColor, value: .null)])
    }
}
#endif

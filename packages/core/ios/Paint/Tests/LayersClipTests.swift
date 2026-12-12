// Shared container vs per-layer clipping decisions for `LayersPainter` (`BoxGeometry.swift`).
// Platform-independent (CoreGraphics only), compiled and run via `scripts/paint-tests-macos.sh`.

#if CSS_PAINT_TESTS
import CoreGraphics
import Testing
@testable import NitroCss

private typealias CornerRadius = CssPaint.CornerRadius
private typealias LayersClipDecision = CssPaint.LayersClipDecision

@Suite struct LayersClipTests {
    private let borderBox = CssPaint.CssLayerClip.borderBox.rawValue
    private let paddingBox = CssPaint.CssLayerClip.paddingBox.rawValue
    private let textClip = CssPaint.CssLayerClip.text.rawValue

    @Test func sharedUniformCircularRadiiUsesHardwareContainerClip() {
        let radii = Array(repeating: CornerRadius(18), count: 4)
        let d = LayersClipDecision.decide(
            isMask: false,
            layerClips: [borderBox, borderBox, borderBox],
            anyBlend: false,
            sharedClipMatchesContainerBounds: true,
            sharedClipRadii: radii,
            width: 370,
            height: 233
        )
        #expect(d == .containerRoundedRect(radius: 18, cornerBits: 0b1111))

        // Subset of rounded corners (top-left + bottom-right) scales via CSS Backgrounds 3 §5.5.
        let subset = [CornerRadius(80), .zero, CornerRadius(80), .zero]
        let ds = LayersClipDecision.decide(
            isMask: false,
            layerClips: [borderBox, borderBox],
            anyBlend: false,
            sharedClipMatchesContainerBounds: true,
            sharedClipRadii: subset,
            width: 100,
            height: 60
        )
        #expect(ds == .containerRoundedRect(radius: 60, cornerBits: 0b0101))
    }

    @Test func sharedZeroRadiiUsesHardwareContainerRectClip() {
        let d = LayersClipDecision.decide(
            isMask: false,
            layerClips: [borderBox, borderBox],
            anyBlend: false,
            sharedClipMatchesContainerBounds: true,
            sharedClipRadii: Array(repeating: .zero, count: 4),
            width: 200,
            height: 100
        )
        #expect(d == .containerRect)
    }

    @Test func blendedLayersFallBackToPerLayerClipToPreserveBackgroundColorBlending() {
        // `background: url(x), #c00; background-blend-mode: multiply` must not isolate layers on
        // `container`, otherwise `compositingFilter` cannot blend with `background-color` below it.
        let radii = Array(repeating: CornerRadius(18), count: 4)
        let d = LayersClipDecision.decide(
            isMask: false,
            layerClips: [borderBox, borderBox],
            anyBlend: true,
            sharedClipMatchesContainerBounds: true,
            sharedClipRadii: radii,
            width: 370,
            height: 233
        )
        #expect(d == .perLayer)
    }

    @Test func maskLayersAndMixedOrTextClipsFallBackToPerLayerClip() {
        let radii = Array(repeating: CornerRadius(12), count: 4)
        #expect(
            LayersClipDecision.decide(
                isMask: true,
                layerClips: [borderBox, borderBox],
                anyBlend: false,
                sharedClipMatchesContainerBounds: true,
                sharedClipRadii: radii,
                width: 200,
                height: 100
            ) == .perLayer
        )
        #expect(
            LayersClipDecision.decide(
                isMask: false,
                layerClips: [borderBox, paddingBox],
                anyBlend: false,
                sharedClipMatchesContainerBounds: true,
                sharedClipRadii: radii,
                width: 200,
                height: 100
            ) == .perLayer
        )
        #expect(
            LayersClipDecision.decide(
                isMask: false,
                layerClips: [textClip],
                anyBlend: false,
                sharedClipMatchesContainerBounds: true,
                sharedClipRadii: radii,
                width: 200,
                height: 100
            ) == .perLayer
        )
        #expect(
            LayersClipDecision.decide(
                isMask: false,
                layerClips: [],
                anyBlend: false,
                sharedClipMatchesContainerBounds: true,
                sharedClipRadii: radii,
                width: 200,
                height: 100
            ) == .perLayer
        )
    }

    @Test func ellipticalMixedRadiiOrInsetBoxUseSingleContainerMask() {
        // Elliptical corners cannot use CALayer.cornerRadius -> single container CAShapeLayer mask.
        let elliptical = Array(repeating: CornerRadius(24, 12), count: 4)
        #expect(
            LayersClipDecision.decide(
                isMask: false,
                layerClips: [borderBox, borderBox],
                anyBlend: false,
                sharedClipMatchesContainerBounds: true,
                sharedClipRadii: elliptical,
                width: 200,
                height: 100
            ) == .containerMask(clip: borderBox)
        )
        // Mixed non-zero corner radii -> single container CAShapeLayer mask.
        let mixed = [CornerRadius(8), CornerRadius(16), CornerRadius(8), CornerRadius(16)]
        #expect(
            LayersClipDecision.decide(
                isMask: false,
                layerClips: [borderBox, borderBox],
                anyBlend: false,
                sharedClipMatchesContainerBounds: true,
                sharedClipRadii: mixed,
                width: 200,
                height: 100
            ) == .containerMask(clip: borderBox)
        )
        // Inset clip box (padding-box with non-zero border) does not match container bounds -> container mask.
        let uniform = Array(repeating: CornerRadius(12), count: 4)
        #expect(
            LayersClipDecision.decide(
                isMask: false,
                layerClips: [paddingBox, paddingBox],
                anyBlend: false,
                sharedClipMatchesContainerBounds: false,
                sharedClipRadii: uniform,
                width: 200,
                height: 100
            ) == .containerMask(clip: paddingBox)
        )
    }
}
#endif

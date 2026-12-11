// The motion records of one view (crates/css-motion/src/wire.rs): what the engine decided about
// its transitions and animations, read immediately before the paint batch they belong to.
//
//   batch  = record*
//   record = kind:u8 length:u32 payload[length]
//
// A record of a kind this reader doesn't know is skipped by its length.

internal import Foundation

extension CssPaint {
    /// An easing as the engine sends it.
    enum MotionCurve: Equatable {
        /// A cubic Bézier through (0, 0) and (1, 1): the CSS keywords and `cubic-bezier()`.
        case cubic(Float, Float, Float, Float)
        /// `steps(count, position)`; the position is CSS Easing's (`css_schema::StepPosition`).
        case steps(Int, UInt8)
        /// `linear()` points.
        case points([LinearPoint])
        /// A spring of mass 1, at rest after `settle` ms.
        case spring(stiffness: Float, damping: Float, settle: Float)

        static let ease = MotionCurve.cubic(0.25, 0.1, 0.25, 1)
    }

    struct LinearPoint: Equatable {
        var input: Float
        var output: Float
    }

    /// One style starts a transition with the paint that follows.
    struct TransitionSpec: Equatable {
        var style: UInt16
        /// ms.
        var duration: Float
        /// ms; negative: it starts that far in.
        var delay: Float
        var curve: MotionCurve
        /// Where it starts when nothing is on screen (`@starting-style`); `nil`: the value on screen.
        var from: StyleValue?
        /// The start velocity of each component, units per second; empty: at rest.
        var velocity: [Float]
    }

    /// A key frame of one style of an animation.
    struct KeyframeSpec: Equatable {
        var offset: Float
        /// The easing of the segment that starts here.
        var curve: MotionCurve
        /// `nil`: the view's base value.
        var value: StyleValue?
    }

    struct TrackSpec: Equatable {
        var style: UInt16
        var frames: [KeyframeSpec]
    }

    /// One keyframe animation of a view.
    struct AnimationSpec: Equatable {
        var id: UInt32
        var name: String
        /// One iteration, ms.
        var duration: Float
        var delay: Float
        /// −1 is `infinite`.
        var iterations: Float
        /// `normal` 0, `reverse` 1, `alternate` 2, `alternate-reverse` 3.
        var direction: UInt8
        /// `none` 0, `forwards` 1, `backwards` 2, `both` 3.
        var fill: UInt8
        var paused: Bool
        /// ms into its time (delay included), for a view that doesn't have it yet.
        var elapsed: Float
        var curve: MotionCurve
        var tracks: [TrackSpec]
    }

    enum MotionRecord: Equatable {
        case transition(TransitionSpec)
        case cancel(UInt16)
        case animations([AnimationSpec])
    }

    /// The records of a batch; a truncated or malformed record ends the reading (reported in
    /// debug builds), an unknown kind is skipped.
    static func readMotion(_ bytes: UnsafeRawBufferPointer) -> [MotionRecord] {
        var out: [MotionRecord] = []
        var at = 0
        while at + 5 <= bytes.count {
            let kind = bytes[at]
            let length = Int(bytes.loadUnaligned(fromByteOffset: at + 1, as: UInt32.self).littleEndian)
            let start = at + 5
            guard length <= bytes.count - start else {
                report("a motion record runs past its batch")
                return out
            }
            var c = ByteCursor(UnsafeRawBufferPointer(rebasing: bytes[start..<(start + length)]))
            do {
                switch kind {
                case 1: out.append(.transition(try transition(&c)))
                case 2: out.append(.cancel(try c.u16()))
                case 3:
                    var list: [AnimationSpec] = []
                    for _ in 0..<Int(try c.u16()) { list.append(try animation(&c)) }
                    out.append(.animations(list))
                default: break
                }
            } catch {
                report("a motion record of kind \(kind) stopped at \(error)")
                return out
            }
            at = start + length
        }
        return out
    }

    private static func curve(_ c: inout ByteCursor) throws -> MotionCurve {
        switch try c.u8() {
        case 0: return .cubic(try c.f32(), try c.f32(), try c.f32(), try c.f32())
        case 1:
            let n = Int(try c.u16())
            return .steps(n, try c.u8())
        case 2:
            var points: [LinearPoint] = []
            for _ in 0..<Int(try c.u8()) { points.append(LinearPoint(input: try c.f32(), output: try c.f32())) }
            return .points(points)
        case 3: return .spring(stiffness: try c.f32(), damping: try c.f32(), settle: try c.f32())
        case let other: throw ReadError.unknownTag(other)
        }
    }

    private static func transition(_ c: inout ByteCursor) throws -> TransitionSpec {
        let style = try c.u16()
        let duration = try c.f32(), delay = try c.f32()
        let curve = try curve(&c)
        let flags = try c.u8()
        let from: StyleValue? = flags & 1 != 0 ? try StyleValueReader.styleValue(&c) : nil
        var velocity: [Float] = []
        if flags & 2 != 0 {
            for _ in 0..<Int(try c.u8()) { velocity.append(try c.f32()) }
        }
        return TransitionSpec(style: style, duration: duration, delay: delay, curve: curve, from: from, velocity: velocity)
    }

    private static func animation(_ c: inout ByteCursor) throws -> AnimationSpec {
        let id = try c.u32()
        let name = try shortString(&c)
        let duration = try c.f32(), delay = try c.f32(), iterations = try c.f32()
        let direction = try c.u8(), fill = try c.u8()
        let paused = try c.u8() != 0
        let elapsed = try c.f32()
        let curve = try curve(&c)
        var tracks: [TrackSpec] = []
        for _ in 0..<Int(try c.u16()) {
            let style = try c.u16()
            var frames: [KeyframeSpec] = []
            for _ in 0..<Int(try c.u16()) {
                let offset = try c.f32()
                let curve = try self.curve(&c)
                let value: StyleValue? = try c.u8() != 0 ? try StyleValueReader.styleValue(&c) : nil
                frames.append(KeyframeSpec(offset: offset, curve: curve, value: value))
            }
            tracks.append(TrackSpec(style: style, frames: frames))
        }
        return AnimationSpec(id: id, name: name, duration: duration, delay: delay, iterations: iterations, direction: direction,
                             fill: fill, paused: paused, elapsed: elapsed, curve: curve, tracks: tracks)
    }

    /// A string with a `u16` length (an animation's name).
    private static func shortString(_ c: inout ByteCursor) throws -> String {
        let n = Int(try c.u16())
        var bytes: [UInt8] = []
        bytes.reserveCapacity(n)
        for _ in 0..<n { bytes.append(try c.u8()) }
        return String(decoding: bytes, as: UTF8.self)
    }
}

// The curves of motion in closed form: CSS's easing functions and a spring by its stiffness and
// damping. Core Animation plays what it can natively (a cubic easing as a timing function, a
// spring as a `CASpringAnimation`); everything else — key frames of `steps()` and `linear()`, the
// box's shape drawn at each frame of a radius transition — is computed from here once, when the
// animation is added.
//
// `EasingCurve`, `SpringCurve`, `TransitionTiming`. The easing is the engine's `MotionCurve` (a
// spring arrives as stiffness, damping and settle time, computed in Rust:
// crates/css-motion/src/easing.rs).

internal import Foundation

extension CssPaint {
    enum EasingCurve {
        /// A cubic Bézier through (0, 0) and (1, 1): solved for the time as browsers do.
        static func cubic(_ t: Double, _ cp: (Float, Float, Float, Float)) -> Double {
            let (x1, y1, x2, y2) = (Double(cp.0), Double(cp.1), Double(cp.2), Double(cp.3))
            if t <= 0 { return 0 }
            if t >= 1 { return 1 }
            func bez(_ s: Double, _ a: Double, _ b: Double) -> Double {
                let m = 1 - s
                return 3 * m * m * s * a + 3 * m * s * s * b + s * s * s
            }
            func dx(_ s: Double) -> Double {
                let m = 1 - s
                return 3 * m * m * x1 + 6 * m * s * (x2 - x1) + 3 * s * s * (1 - x2)
            }
            var s = t
            for _ in 0..<8 {
                let e = bez(s, x1, x2) - t
                if abs(e) < 1e-7 { return bez(s, y1, y2) }
                let d = dx(s)
                if abs(d) < 1e-6 { break }
                s -= e / d
            }
            var lo = 0.0, hi = 1.0
            s = t
            for _ in 0..<60 {
                let x = bez(s, x1, x2)
                if abs(x - t) < 1e-7 { break }
                if x < t { lo = s } else { hi = s }
                s = (lo + hi) / 2
            }
            return bez(s, y1, y2)
        }

        /// `steps(n, position)` (CSS Easing 1 §3.1); an unknown position is `jump-end`.
        static func steps(_ t: Double, count: Int, position: UInt8) -> Double {
            let n = max(count, 1)
            // 0 jump-start, 1 jump-end, 2 jump-none, 3 jump-both.
            var step = (t * Double(n)).rounded(.down)
            if position == 0 || position == 3 { step += 1 }
            if t >= 0, step < 0 { step = 0 }
            let jumps: Double = switch position {
            case 2: Double(max(n - 1, 1))
            case 3: Double(n + 1)
            default: Double(n)
            }
            if t <= 1, step > jumps { step = jumps }
            return step / jumps
        }

        /// `linear()` (CSS Easing 2 §3): piecewise linear between the points by their inputs.
        static func linear(_ t: Double, _ points: [LinearPoint]) -> Double {
            guard let first = points.first, let last = points.last else { return t }
            if points.count == 1 { return Double(first.output) }
            func at(_ a: LinearPoint, _ b: LinearPoint) -> Double {
                let (ai, bi) = (Double(a.input), Double(b.input))
                if bi == ai { return Double(b.output) }
                return Double(a.output) + (t - ai) / (bi - ai) * Double(b.output - a.output)
            }
            if t < Double(first.input) { return at(points[0], points[1]) }
            if t >= Double(last.input) {
                return Double(last.input) < t ? at(points[points.count - 2], last) : Double(last.output)
            }
            var i = 0
            while i + 1 < points.count, Double(points[i + 1].input) <= t { i += 1 }
            return at(points[i], points[i + 1])
        }
    }

    /// A spring of mass 1 that moves a value from 0 to 1; `x(t)` is how far from the target it
    /// still is (1 at the start).
    struct SpringCurve: Equatable {
        let omega: Double
        let zeta: Double

        init(stiffness: Double, damping: Double) {
            omega = max(stiffness, 1e-9).squareRoot()
            zeta = damping / (2 * omega)
        }

        /// The displacement from the target and its derivative, for a start velocity `v0` toward
        /// the target in distances per second.
        func state(_ t: Double, v0: Double = 0) -> (x: Double, v: Double) {
            // x'' + 2ζω x' + ω² x = 0, x(0) = 1, x'(0) = −v0.
            let w = omega, z = zeta, dx0 = -v0
            if z < 1 - 1e-9 {
                let wd = w * (1 - z * z).squareRoot()
                let a = 1.0, b = (dx0 + z * w) / wd
                let e = exp(-z * w * t), c = cos(wd * t), s = sin(wd * t)
                let x = e * (a * c + b * s)
                let v = e * ((-z * w) * (a * c + b * s) + (-a * wd * s + b * wd * c))
                return (x, v)
            } else if z > 1 + 1e-9 {
                let r = w * (z * z - 1).squareRoot()
                let r1 = -z * w + r, r2 = -z * w - r
                let c2 = (dx0 - r1) / (r2 - r1), c1 = 1 - c2
                let e1 = exp(r1 * t), e2 = exp(r2 * t)
                return (c1 * e1 + c2 * e2, c1 * r1 * e1 + c2 * r2 * e2)
            } else {
                let b = dx0 + w
                let e = exp(-w * t)
                return ((1 + b * t) * e, (b - w * (1 + b * t)) * e)
            }
        }

        /// The progress (0 → 1) at `t` s.
        func value(_ t: Double, v0: Double = 0) -> Double { 1 - state(t, v0: v0).x }
    }

    /// The time course of a transition: how long it runs after its delay, and its progress
    /// (0 → 1, beyond for a spring that overshoots) at each moment of it.
    struct TransitionTiming {
        /// After the delay, s: the duration, or a spring's settle time.
        let seconds: Double
        let curve: MotionCurve
        /// A spring's start velocity, in distances per second.
        let velocity: Double

        init(_ t: TransitionSpec, velocity: Double = 0) {
            curve = t.curve
            self.velocity = velocity
            if case .spring(_, _, let settle) = t.curve {
                seconds = Double(max(settle, 0)) / 1000
            } else {
                seconds = Double(max(t.duration, 0)) / 1000
            }
        }

        /// The progress `elapsed` s after the delay.
        func progress(_ elapsed: Double) -> Double {
            if seconds <= 0 { return 1 }
            let t = min(max(elapsed / seconds, 0), 1)
            switch curve {
            case .cubic(let a, let b, let c, let d): return EasingCurve.cubic(t, (a, b, c, d))
            case .steps(let n, let position): return EasingCurve.steps(t, count: n, position: position)
            case .points(let points): return EasingCurve.linear(t, points)
            case .spring(let stiffness, let damping, _):
                if elapsed >= seconds { return 1 }
                return SpringCurve(stiffness: Double(stiffness), damping: Double(damping)).value(max(elapsed, 0), v0: velocity)
            }
        }
    }
}

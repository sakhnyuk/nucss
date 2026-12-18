//! Test vectors a host's animator is checked against: the motion records as bytes with what they decode to, the
//! curves on a grid of inputs, and where a keyframe animation is at a grid of times.
//!
//! A host that plays motion itself (Android: `packages/nitro-ui/android`, the `motion` package) has its own
//! reader of the records and its own port of the curves and of the timing model. Its tests read the committed files
//! in `tests/vectors/`. These tests check them against what the code produces. Only the contents of `easing.txt`
//! depend on the platform math library and are checked separately. `MOTION_VECTORS_WRITE=1` rewrites all files.
//!
//! Text forms (one line each, fields separated by a space):
//!
//! ```text
//! curve   = cubic:x1,y1,x2,y2 | steps:count,position | points:in,out;in,out;… | spring:stiffness,damping,settle
//! value   = - | the hex of the bytes of `write_style_value`
//!
//! records-*.txt
//!   transition <style> <duration> <delay> <curve> <from value> <velocities, comma separated, or ->
//!   cancel <style>
//!   animations <count>
//!   animation <id> <name> <duration> <delay> <iterations> <direction> <fill> <paused> <elapsed> <curve> <tracks>
//!   track <style> <frames>
//!   frame <offset> <curve> <value>
//!
//! easing.txt
//!   curve <curve> <t> <output>                     `sample::curve`
//!   spring <duration ms> <bounce> <v0> <curve> <t s> <progress>
//!                                                  `transition_curve` and the spring's progress `t` s in
//!
//! timing.txt
//!   at <duration> <delay> <iterations> <direction> <fill> <elapsed s> <phase> <iteration> <progress or ->
//!   segment <offset>@<curve>|<offset>@<curve>|… <progress> <from> <to> <share>
//! ```
//!
//! Numbers are printed with Rust's shortest form that reads back to the same value.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;

use css_motion::decl::AnimationItem;
use css_motion::easing::Spring;
use css_motion::sample::{self, Phase};
use css_motion::wire::{self, Animation, Curve, Frame, Record, Track, Transition};
use css_motion::transition_curve;
use css_paint::{StyleValue, write_style_value};
use css_schema::motion::{AnimationDirection, Composition, FillMode};
use css_schema::{Easing, LinearPoint, StepPosition, StyleProp};

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/vectors")
}

fn step_code(p: StepPosition) -> u8 {
    match p {
        StepPosition::JumpStart => 0,
        StepPosition::JumpEnd => 1,
        StepPosition::JumpNone => 2,
        StepPosition::JumpBoth => 3,
        StepPosition::Unknown(c) => c,
    }
}

fn curve_text(c: &Curve) -> String {
    match c {
        Curve::Cubic([a, b, c, d]) => format!("cubic:{a},{b},{c},{d}"),
        Curve::Steps(n, p) => format!("steps:{n},{}", step_code(*p)),
        Curve::Points(points) => {
            let list: Vec<String> = points
                .iter()
                .map(|p| format!("{},{}", p.input, p.output))
                .collect();
            format!("points:{}", list.join(";"))
        }
        Curve::Spring {
            stiffness,
            damping,
            settle,
        } => format!("spring:{stiffness},{damping},{settle}"),
    }
}

fn value_text(v: Option<&StyleValue>) -> String {
    let Some(v) = v else {
        return "-".to_owned();
    };
    let mut bytes = Vec::new();
    write_style_value(&mut bytes, v);
    bytes.iter().fold(String::new(), |mut s, b| {
        write!(s, "{b:02x}").unwrap();
        s
    })
}

fn records_text(records: &[Record]) -> String {
    let mut out = String::new();
    for r in records {
        match r {
            Record::Transition(t) => {
                let velocity = if t.velocity.is_empty() {
                    "-".to_owned()
                } else {
                    t.velocity
                        .iter()
                        .map(f32::to_string)
                        .collect::<Vec<_>>()
                        .join(",")
                };
                writeln!(
                    out,
                    "transition {} {} {} {} {} {}",
                    t.style.code(),
                    t.duration,
                    t.delay,
                    curve_text(&t.curve),
                    value_text(t.from.as_ref()),
                    velocity
                )
                .unwrap();
            }
            Record::Cancel(style) => writeln!(out, "cancel {}", style.code()).unwrap(),
            Record::Animations(list) => {
                writeln!(out, "animations {}", list.len()).unwrap();
                for a in list {
                    writeln!(
                        out,
                        "animation {} {} {} {} {} {} {} {} {} {} {}",
                        a.id,
                        a.name,
                        a.duration,
                        a.delay,
                        a.iterations,
                        a.direction.code(),
                        a.fill.code(),
                        u8::from(a.paused),
                        a.elapsed,
                        curve_text(&a.curve),
                        a.tracks.len()
                    )
                    .unwrap();
                    for t in &a.tracks {
                        writeln!(out, "track {} {}", t.style.code(), t.frames.len()).unwrap();
                        for f in &t.frames {
                            writeln!(
                                out,
                                "frame {} {} {}",
                                f.offset,
                                curve_text(&f.curve),
                                value_text(f.value.as_ref())
                            )
                            .unwrap();
                        }
                    }
                }
            }
        }
    }
    out
}

fn points(list: &[(f32, f32)]) -> Vec<LinearPoint> {
    list.iter()
        .map(|(input, output)| LinearPoint {
            input: *input,
            output: *output,
        })
        .collect()
}

fn transition(style: StyleProp, curve: Curve) -> Transition {
    Transition {
        style,
        duration: 200.0,
        delay: 0.0,
        curve,
        from: None,
        velocity: Vec::new(),
    }
}

fn animation(id: u32, name: &str, tracks: Vec<Track>) -> Animation {
    Animation {
        id,
        name: name.to_owned(),
        duration: 1000.0,
        delay: 0.0,
        iterations: 1.0,
        direction: AnimationDirection::Normal,
        fill: FillMode::None,
        paused: false,
        elapsed: 0.0,
        curve: Curve::EASE,
        tracks,
    }
}

/// The batches: every record kind, every easing tag, both flags, every direction and fill.
fn batches() -> Vec<(&'static str, Vec<Record>)> {
    let rgba = |r, g, b, a| StyleValue::Rgba { r, g, b, a };
    let transitions = vec![
        Record::Transition(transition(StyleProp::Opacity, Curve::EASE)),
        Record::Transition(Transition {
            delay: -50.0,
            ..transition(StyleProp::Opacity, Curve::Cubic([0.0, 0.0, 1.0, 1.0]))
        }),
        Record::Transition(Transition {
            duration: 500.0,
            from: Some(StyleValue::Numbers(Arc::from([0.0, -12.0, 0.0]))),
            velocity: vec![120.0, 0.0, -3.5],
            ..transition(
                StyleProp::Translate,
                Curve::Spring {
                    stiffness: 157.9,
                    damping: 18.8,
                    settle: 812.5,
                },
            )
        }),
        Record::Transition(Transition {
            velocity: vec![0.25],
            ..transition(StyleProp::Opacity, Curve::Steps(4, StepPosition::JumpNone))
        }),
        Record::Transition(Transition {
            from: Some(rgba(255, 0, 0, 128)),
            ..transition(
                StyleProp::BackgroundColor,
                Curve::Points(points(&[(0.0, 0.0), (0.25, 0.75), (1.0, 1.0)])),
            )
        }),
        Record::Transition(Transition {
            from: Some(StyleValue::Null),
            ..transition(StyleProp::BoxShadow, Curve::Steps(1, StepPosition::JumpStart))
        }),
        Record::Cancel(StyleProp::BackgroundColor),
        Record::Cancel(StyleProp::Rotate),
    ];
    let frames = |values: &[Option<StyleValue>]| -> Vec<Frame> {
        let last = values.len().saturating_sub(1).max(1) as f32;
        values
            .iter()
            .enumerate()
            .map(|(i, v)| Frame {
                offset: i as f32 / last,
                curve: Curve::EASE,
                value: v.clone(),
            })
            .collect()
    };
    let animations = vec![
        Record::Animations(vec![
            Animation {
                duration: 450.0,
                delay: 100.0,
                iterations: -1.0,
                direction: AnimationDirection::Alternate,
                fill: FillMode::Both,
                paused: true,
                elapsed: 30.0,
                curve: Curve::Steps(4, StepPosition::JumpNone),
                ..animation(
                    7,
                    "pop",
                    vec![Track {
                        style: StyleProp::Opacity,
                        frames: vec![
                            Frame {
                                offset: 0.0,
                                curve: Curve::EASE,
                                value: None,
                            },
                            Frame {
                                offset: 0.3,
                                curve: Curve::Points(points(&[(0.0, 0.0), (1.0, 1.0)])),
                                value: Some(StyleValue::Number(0.25)),
                            },
                            Frame {
                                offset: 1.0,
                                curve: Curve::Steps(3, StepPosition::JumpBoth),
                                value: Some(StyleValue::Number(1.0)),
                            },
                        ],
                    }],
                )
            },
            Animation {
                delay: -250.0,
                iterations: 2.5,
                direction: AnimationDirection::Reverse,
                fill: FillMode::Forwards,
                ..animation(
                    8,
                    "поворот",
                    vec![
                        Track {
                            style: StyleProp::BackgroundColor,
                            frames: frames(&[
                                Some(rgba(0, 0, 255, 255)),
                                None,
                                Some(rgba(255, 128, 0, 255)),
                            ]),
                        },
                        Track {
                            style: StyleProp::BorderTopLeftRadius,
                            frames: frames(&[
                                Some(StyleValue::Number(4.0)),
                                Some(StyleValue::Pair(20.0, 10.0)),
                            ]),
                        },
                    ],
                )
            },
            Animation {
                direction: AnimationDirection::AlternateReverse,
                fill: FillMode::Backwards,
                iterations: 0.0,
                ..animation(9, "no-tracks", Vec::new())
            },
        ]),
        // A node whose animations all stopped.
        Record::Animations(Vec::new()),
    ];
    let mut mixed = transitions.clone();
    mixed.extend(animations.clone());
    vec![
        ("records-transitions", transitions),
        ("records-animations", animations),
        ("records-mixed", mixed),
        ("records-empty", Vec::new()),
    ]
}

/// A batch with records of kinds no reader knows around known ones: skipped by their lengths.
fn unknown_kinds() -> (Vec<u8>, String) {
    let known = [
        Record::Cancel(StyleProp::Opacity),
        Record::Transition(transition(StyleProp::Scale, Curve::EASE)),
    ];
    let mut bytes = vec![200u8];
    bytes.extend_from_slice(&3u32.to_le_bytes());
    bytes.extend_from_slice(&[9, 9, 9]);
    bytes.extend(wire::encode(&known[..1]));
    bytes.push(77);
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend(wire::encode(&known[1..]));
    (bytes, records_text(&known))
}

fn curves() -> Vec<Curve> {
    vec![
        Curve::Cubic([0.0, 0.0, 1.0, 1.0]),
        Curve::EASE,
        Curve::Cubic([0.42, 0.0, 1.0, 1.0]),
        Curve::Cubic([0.0, 0.0, 0.58, 1.0]),
        Curve::Cubic([0.42, 0.0, 0.58, 1.0]),
        // Outputs outside 0 … 1.
        Curve::Cubic([0.3, -0.5, 0.7, 1.6]),
        Curve::Steps(1, StepPosition::JumpStart),
        Curve::Steps(1, StepPosition::JumpEnd),
        Curve::Steps(4, StepPosition::JumpStart),
        Curve::Steps(4, StepPosition::JumpEnd),
        Curve::Steps(4, StepPosition::JumpNone),
        Curve::Steps(4, StepPosition::JumpBoth),
        Curve::Steps(1, StepPosition::JumpNone),
        Curve::Points(points(&[(0.0, 0.0), (1.0, 1.0)])),
        Curve::Points(points(&[(0.0, 0.0), (0.25, 0.75), (1.0, 1.0)])),
        // A jump (two points at one input) and an overshoot.
        Curve::Points(points(&[(0.0, 0.0), (0.5, 0.2), (0.5, 0.8), (0.8, 1.2), (1.0, 1.0)])),
        // It starts after 0 and ends before 1.
        Curve::Points(points(&[(0.2, 0.1), (0.7, 0.9)])),
        Curve::Points(points(&[(0.5, 0.4)])),
        Curve::Points(Vec::new()),
        Curve::Points(css_motion::easing::spring_points(0.3)),
        // No easing of a segment: linear.
        Curve::Spring {
            stiffness: 100.0,
            damping: 10.0,
            settle: 900.0,
        },
    ]
}

fn easing_text() -> String {
    let mut out = String::new();
    let grid: Vec<f64> = (0..=40).map(|i| f64::from(i) / 40.0).collect();
    for c in curves() {
        for t in grid.iter().copied().chain([-0.25, 0.125 + 1e-9, 0.2499999, 1.25]) {
            writeln!(out, "curve {} {} {}", curve_text(&c), t, sample::curve(&c, t)).unwrap();
        }
    }
    // Springs as a transition plays them: the numbers the host gets, and the progress.
    for (duration, bounce) in [
        (500.0f32, 0.0f32),
        (500.0, 0.3),
        (800.0, 0.6),
        (300.0, -0.4),
        (1000.0, 0.9),
    ] {
        for v0 in [0.0f64, 2.5, -1.5] {
            let curve = transition_curve(&Easing::Spring(bounce), duration, v0);
            let Curve::Spring { settle, .. } = curve else {
                unreachable!("a spring");
            };
            let spring = Spring::new(f64::from(duration) / 1000.0, f64::from(bounce));
            let end = f64::from(settle) / 1000.0;
            for i in 0..=24 {
                let t = end * f64::from(i) / 24.0;
                writeln!(
                    out,
                    "spring {} {} {} {} {} {}",
                    duration,
                    bounce,
                    v0,
                    curve_text(&curve),
                    t,
                    1.0 - spring.displacement(1.0, -v0, t)
                )
                .unwrap();
            }
        }
    }
    out
}

fn timing_text() -> String {
    let mut out = String::new();
    let directions = [
        AnimationDirection::Normal,
        AnimationDirection::Reverse,
        AnimationDirection::Alternate,
        AnimationDirection::AlternateReverse,
    ];
    let fills = [
        FillMode::None,
        FillMode::Forwards,
        FillMode::Backwards,
        FillMode::Both,
    ];
    // (duration ms, delay ms, iterations)
    let shapes = [
        (1000.0f32, 0.0f32, 1.0f32),
        (1000.0, 500.0, 2.0),
        (1000.0, -250.0, 2.5),
        (400.0, 0.0, -1.0),
        (400.0, 300.0, 0.5),
        (1000.0, 0.0, 0.0),
        (0.0, 200.0, 3.0),
        (0.0, 0.0, -1.0),
        (750.0, -2000.0, 3.0),
    ];
    for (duration, delay, iterations) in shapes {
        for direction in directions {
            for fill in fills {
                let item = AnimationItem {
                    name: "a".to_owned(),
                    duration,
                    delay,
                    iterations,
                    direction,
                    fill,
                    paused: false,
                    easing: Easing::Linear,
                    composition: Composition::Replace,
                };
                for i in -2..=28 {
                    let elapsed = f64::from(i) * 0.125;
                    let at = sample::at(&item, elapsed);
                    let phase = match at.phase {
                        Phase::Before => 0,
                        Phase::Active => 1,
                        Phase::After => 2,
                    };
                    let progress = at.progress.map_or("-".to_owned(), |p| p.to_string());
                    writeln!(
                        out,
                        "at {} {} {} {} {} {} {} {} {}",
                        duration,
                        delay,
                        iterations,
                        direction.code(),
                        fill.code(),
                        elapsed,
                        phase,
                        at.iteration,
                        progress
                    )
                    .unwrap();
                }
            }
        }
    }
    let tracks: Vec<Vec<(f32, Curve)>> = vec![
        vec![(0.0, Curve::EASE), (1.0, Curve::EASE)],
        vec![
            (0.0, Curve::Cubic([0.0, 0.0, 1.0, 1.0])),
            (0.3, Curve::Steps(4, StepPosition::JumpEnd)),
            (0.8, Curve::EASE),
            (1.0, Curve::EASE),
        ],
        // Two frames at one offset: the last counts.
        vec![
            (0.0, Curve::EASE),
            (0.5, Curve::EASE),
            (0.5, Curve::Cubic([0.42, 0.0, 1.0, 1.0])),
            (1.0, Curve::EASE),
        ],
        // It starts after 0 and ends before 1.
        vec![(0.2, Curve::EASE), (0.6, Curve::EASE)],
        vec![(0.5, Curve::EASE)],
    ];
    for frames in &tracks {
        let slice: Vec<Frame> = frames
            .iter()
            .map(|(offset, curve)| Frame {
                offset: *offset,
                curve: curve.clone(),
                value: None,
            })
            .collect();
        let text: Vec<String> = frames
            .iter()
            .map(|(offset, curve)| format!("{offset}@{}", curve_text(curve)))
            .collect();
        for i in 0..=20 {
            let progress = f64::from(i) / 20.0;
            let (from, to, share) = sample::segment(&slice, progress).expect("frames");
            writeln!(out, "segment {} {} {} {} {}", text.join("|"), progress, from, to, share)
                .unwrap();
        }
    }
    out
}

fn records_and_timing() -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for (name, records) in batches() {
        let bytes = wire::encode(&records);
        // What a host reads is what the reference decoder reads.
        assert_eq!(wire::decode(&bytes).expect("decodes"), records, "{name}");
        out.push((format!("{name}.bin"), bytes));
        out.push((format!("{name}.txt"), records_text(&records).into_bytes()));
    }
    let (bytes, text) = unknown_kinds();
    assert_eq!(records_text(&wire::decode(&bytes).expect("decodes")), text);
    out.push(("records-unknown-kinds.bin".to_owned(), bytes));
    out.push(("records-unknown-kinds.txt".to_owned(), text.into_bytes()));
    out.push(("timing.txt".to_owned(), timing_text().into_bytes()));
    out
}

fn writing_vectors() -> bool {
    std::env::var_os("MOTION_VECTORS_WRITE").is_some()
}

const EASING: &str = "easing.txt";

#[test]
fn committed_records_timing_and_vector_file_set() {
    let dir = dir();
    let write = writing_vectors();
    if write {
        std::fs::create_dir_all(&dir).expect("the vectors directory");
    }
    let files = records_and_timing();
    let mut stale = Vec::new();
    for (name, bytes) in &files {
        let path = dir.join(name);
        if write {
            std::fs::write(&path, bytes).expect("a vector file");
        } else if std::fs::read(&path).ok().as_deref() != Some(bytes.as_slice()) {
            stale.push(name.clone());
        }
    }
    // Keep a single writer for the whole directory, even when the tests run in parallel.
    let easing = dir.join(EASING);
    if write {
        std::fs::write(easing, easing_text()).expect(EASING);
    } else if !easing.is_file() {
        stale.push(EASING.to_owned());
    }
    // A file here that the code no longer produces would be read by a host's tests as a vector.
    let mut known: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
    known.push(EASING);
    for entry in std::fs::read_dir(&dir).expect("tests/vectors") {
        let name = entry.expect("an entry").file_name().to_string_lossy().into_owned();
        if !known.contains(&name.as_str()) {
            stale.push(format!("{name} (not produced any more)"));
        }
    }
    assert!(
        stale.is_empty(),
        "tests/vectors differs from the code: {stale:?}. Run with MOTION_VECTORS_WRITE=1 and check the diff."
    );
}

#[test]
fn committed_easing_matches_platform_math() {
    if writing_vectors() {
        return;
    }
    let committed = std::fs::read(dir().join(EASING)).expect(EASING);
    assert!(
        committed == easing_text().as_bytes(),
        "tests/vectors/easing.txt differs from the code. Run with MOTION_VECTORS_WRITE=1 and check the diff."
    );
}

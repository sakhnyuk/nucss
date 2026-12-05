//! The fixtures `conformance/bench/export.ts` writes: each scenario as the calls its harness made
//! (`conformance/lib/record.ts`), and what each node's frame is expected to be.

use std::ffi::c_int;
use std::path::Path;

use nucss_engine::Node;
use nucss_engine::ffi::*;
use serde::Deserialize;
use serde_json::Value;

pub type Frame = [f32; 4];

#[derive(Deserialize)]
pub struct File {
    pub format: u32,
    pub repository: String,
    pub dirty: bool,
    #[serde(rename = "nitroUI")]
    pub nitro_ui: String,
    pub chrome: String,
    pub date: String,
    /// Op names: an op is `[index into names, ...arguments]`.
    pub names: Vec<String>,
    pub scenarios: Vec<Scenario>,
}

#[derive(serde::Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Chrome,
    Yoga,
    Golden,
}

/// Read from `[label, node, offset (-1: none), golden x, y, w, h, ...expect]` (export.ts `packCheck`).
pub struct Check {
    pub label: String,
    pub node: u32,
    pub offset: Option<u32>,
    pub expect: Option<Frame>,
    pub golden: Frame,
}

#[derive(Deserialize)]
pub struct Named {
    #[serde(rename = "do")]
    pub apply: Vec<Vec<Value>>,
    pub undo: Vec<Vec<Value>>,
}

#[derive(Deserialize)]
pub struct Scenario {
    pub name: String,
    pub group: String,
    pub source: Source,
    pub tolerance: f32,
    pub sheets: Vec<String>,
    pub ops: Vec<Vec<Value>>,
    #[serde(deserialize_with = "checks")]
    pub checks: Vec<Vec<Check>>,
    #[serde(default)]
    pub named: indexmap_like::Ordered<Named>,
    /// Paint values to check: `[label, node, text, expected, the engine's at export]`
    /// (conformance/bench/check-values.ts reads them; nuc-bench only collects the paint).
    #[serde(default)]
    pub values: Vec<(String, u32, bool, Value, Value)>,
    pub error: Option<String>,
}

/// Named changes in the order the fixture lists them (serde_json's map is ordered by key; the
/// order of the file is kept here so reports list them as written).
pub mod indexmap_like {
    use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};

    pub struct Ordered<T>(pub Vec<(String, T)>);

    impl<T> Default for Ordered<T> {
        fn default() -> Self {
            Ordered(Vec::new())
        }
    }

    impl<'de, T: Deserialize<'de>> Deserialize<'de> for Ordered<T> {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            struct V<T>(std::marker::PhantomData<T>);
            impl<'de, T: Deserialize<'de>> Visitor<'de> for V<T> {
                type Value = Ordered<T>;
                fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                    f.write_str("a map")
                }
                fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<Self::Value, A::Error> {
                    let mut v = Vec::new();
                    while let Some((k, t)) = m.next_entry::<String, T>()? {
                        v.push((k, t));
                    }
                    Ok(Ordered(v))
                }
            }
            d.deserialize_map(V(std::marker::PhantomData))
        }
    }
}

fn checks<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Vec<Check>>, D::Error> {
    use serde::de::Error;
    let raw: Vec<Vec<Vec<Value>>> = Deserialize::deserialize(d)?;
    let quad = |v: &[Value]| -> Result<Frame, D::Error> {
        let mut f = [0.0f32; 4];
        for (i, x) in v.iter().take(4).enumerate() {
            f[i] = num(x).map_err(D::Error::custom)? as f32;
        }
        Ok(f)
    };
    raw.iter()
        .map(|pass| {
            pass.iter()
                .map(|c| {
                    if c.len() < 7 {
                        return Err(D::Error::custom("a check needs 7 values"));
                    }
                    let label = c[0].as_str().unwrap_or_default().to_owned();
                    let node = num(&c[1]).map_err(D::Error::custom)? as u32;
                    let offset = num(&c[2]).map_err(D::Error::custom)?;
                    let golden = quad(&c[3..7])?;
                    let expect = match c.len() {
                        7 => None,
                        8 => Some(golden),
                        11 => Some(quad(&c[7..11])?),
                        _ => return Err(D::Error::custom("a check has 7, 8 or 11 values")),
                    };
                    Ok(Check {
                        label,
                        node,
                        offset: (offset >= 0.0).then_some(offset as u32),
                        expect,
                        golden,
                    })
                })
                .collect()
        })
        .collect()
}

pub fn load(path: &Path) -> Result<File, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut file: File = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if file.format != 1 {
        return Err(format!("{}: format {} (this nuc-bench reads 1)", path.display(), file.format));
    }
    // Names in place of their indices, once.
    let names = std::mem::take(&mut file.names);
    let name = |op: &mut Vec<Value>| {
        if let Some(i) = op.first().and_then(Value::as_u64)
            && let Some(n) = names.get(i as usize)
        {
            op[0] = Value::String(n.clone());
        }
    };
    for s in &mut file.scenarios {
        s.ops.iter_mut().for_each(name);
        for (_, n) in &mut s.named.0 {
            n.apply.iter_mut().for_each(name);
            n.undo.iter_mut().for_each(name);
        }
    }
    Ok(file)
}

/// A text's measure model (`conformance/lib/record.ts` `MeasureModel`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Model {
    /// `conformance/css/measure.ts` `measureWords`.
    Words { words: f64, word: f64, line: f64 },
    /// `conformance/lib/text.ts` `measureText` (UILabel).
    Label { words: f64, word: f64, line: f64 },
}

type F = unsafe extern "C" fn(*mut Node, f32);
type FU = unsafe extern "C" fn(*mut Node, f32, c_int);
type I = unsafe extern "C" fn(*mut Node, c_int);
type EFU = unsafe extern "C" fn(*mut Node, c_int, f32, c_int);
type EF = unsafe extern "C" fn(*mut Node, c_int, f32);

/// One call, decoded once. Node arguments are indices into the replay's node table.
#[derive(Clone, Debug)]
pub enum Op {
    Create(u32, f32),
    Destroy(u32),
    Append(u32, u32),
    Insert(u32, u32, u32),
    Remove(u32, u32),
    Solve(u32, f32, f32),
    Apply(u32),
    MarkDirty(u32),
    Scale(u32, f32),
    Hidden(u32, bool),
    F(F, u32, f32),
    FU(FU, u32, f32, c_int),
    I(I, u32, c_int),
    EFU(EFU, u32, c_int, f32, c_int),
    EF(EF, u32, c_int, f32),
    FrameCallback(u32, u64),
    MeasureCallback(u32, u64),
    MinContent(u32, u64),
    Measure(u64, Model),
    Sheet(usize),
    Environment([f32; 8], bool),
    ReducedMotion(bool),
    /// The harness registered a painter (the replay always has one).
    Painter,
    Element(u32, u16),
    Class(u32, String),
    States(u32, u8),
    Flags(u32, u8),
    Attribute(u32, String, String),
    /// A component's `layout` prop: the fields it has (`nuc_node_set_inline_mask`).
    InlineMask(u32, u64),
    /// Its `display` (`nuc_node_set_display`).
    Display(u32, u8),
    /// The document root, known by this id from now on (`nuc_document_root`).
    DocumentRoot(u32),
}

fn num(v: &Value) -> Result<f64, String> {
    match v {
        Value::Number(n) => n.as_f64().ok_or_else(|| format!("bad number {n}")),
        Value::Bool(b) => Ok(f64::from(u8::from(*b))),
        Value::Null => Ok(f64::NAN), // JSON has no NaN: JSON.stringify writes null
        _ => Err(format!("not a number: {v}")),
    }
}

/// Decodes `["NLSetPadding", node, edge, value, unit]` and the like.
pub fn decode(op: &[Value]) -> Result<Op, String> {
    let name = op.first().and_then(Value::as_str).ok_or("an op without a name")?;
    let a = |i: usize| -> Result<f64, String> {
        num(op.get(i).ok_or_else(|| format!("{name}: argument {i} missing"))?)
    };
    let n = |i: usize| a(i).map(|v| v as u32);
    let f = |i: usize| a(i).map(|v| v as f32);
    let int = |i: usize| a(i).map(|v| v as c_int);
    let fu = |g: FU| Ok(Op::FU(g, n(1)?, f(2)?, int(3)?));
    let fi = |g: I| Ok(Op::I(g, n(1)?, int(2)?));
    let ff = |g: F| Ok(Op::F(g, n(1)?, f(2)?));
    let efu = |g: EFU| Ok(Op::EFU(g, n(1)?, int(2)?, f(3)?, int(4)?));
    match name {
        "NLCreate" => Ok(Op::Create(n(1)?, f(2)?)),
        "NLDestroy" => Ok(Op::Destroy(n(1)?)),
        "NLAppendChild" => Ok(Op::Append(n(1)?, n(2)?)),
        "NLInsertBefore" => Ok(Op::Insert(n(1)?, n(2)?, n(3)?)),
        "NLRemoveChild" => Ok(Op::Remove(n(1)?, n(2)?)),
        "NLSolve" => Ok(Op::Solve(n(1)?, f(2)?, f(3)?)),
        "NLApplyLayout" => Ok(Op::Apply(n(1)?)),
        "NLMarkDirty" => Ok(Op::MarkDirty(n(1)?)),
        "NLSetScale" => Ok(Op::Scale(n(1)?, f(2)?)),
        "NLSetHidden" => Ok(Op::Hidden(n(1)?, a(2)? != 0.0)),
        "NLSetWidth" => fu(NLSetWidth),
        "NLSetHeight" => fu(NLSetHeight),
        "NLSetMinWidth" => fu(NLSetMinWidth),
        "NLSetMaxWidth" => fu(NLSetMaxWidth),
        "NLSetMinHeight" => fu(NLSetMinHeight),
        "NLSetMaxHeight" => fu(NLSetMaxHeight),
        "NLSetRowGap" => fu(NLSetRowGap),
        "NLSetColumnGap" => fu(NLSetColumnGap),
        "NLSetFlexGrow" => ff(NLSetFlexGrow),
        "NLSetFlexShrink" => ff(NLSetFlexShrink),
        "NLSetFlexBasis" => ff(NLSetFlexBasis),
        "NLSetAspectRatio" => ff(NLSetAspectRatio),
        "NLSetFlexDirection" => fi(NLSetFlexDirection),
        "NLSetFlexWrap" => fi(NLSetFlexWrap),
        "NLSetJustifyContent" => fi(NLSetJustifyContent),
        "NLSetAlignItems" => fi(NLSetAlignItems),
        "NLSetAlignSelf" => fi(NLSetAlignSelf),
        "NLSetPositionType" => fi(NLSetPositionType),
        "NLSetOverflow" => fi(NLSetOverflow),
        "NLSetInset" => efu(NLSetInset),
        "NLSetMargin" => efu(NLSetMargin),
        "NLSetPadding" => efu(NLSetPadding),
        "NLSetBorder" => Ok(Op::EF(NLSetBorder, n(1)?, int(2)?, f(3)?)),
        "NLSetFrameCallback" => Ok(Op::FrameCallback(n(1)?, a(2)? as u64)),
        "NLSetMeasureCallback" => Ok(Op::MeasureCallback(n(1)?, a(2)? as u64)),
        "nuc_node_set_min_content" => Ok(Op::MinContent(n(1)?, a(2)? as u64)),
        "measure" => {
            let model = op.get(2).and_then(Value::as_str).ok_or("measure: no model")?;
            let (words, word, line) = (a(3)?, a(4)?, a(5)?);
            let m = match model {
                "words" => Model::Words { words, word, line },
                "label" => Model::Label { words, word, line },
                other => return Err(format!("unknown measure model {other}")),
            };
            Ok(Op::Measure(a(1)? as u64, m))
        }
        "nuc_set_stylesheet" => Ok(Op::Sheet(a(1)? as usize)),
        "nuc_set_environment" => Ok(Op::Environment(
            [f(1)?, f(2)?, 0.0, f(4)?, f(5)?, f(6)?, f(7)?, f(8)?],
            a(3)? != 0.0,
        )),
        "nuc_set_reduced_motion" => Ok(Op::ReducedMotion(a(1)? != 0.0)),
        "nuc_set_painter" => Ok(Op::Painter),
        "nuc_node_set_element" => Ok(Op::Element(n(1)?, a(2)? as u16)),
        "nuc_node_set_class_name" => Ok(Op::Class(
            n(1)?,
            op.get(2).and_then(Value::as_str).ok_or("class: no string")?.to_owned(),
        )),
        "nuc_node_set_states" => Ok(Op::States(n(1)?, a(2)? as u8)),
        "nuc_node_set_flags" => Ok(Op::Flags(n(1)?, a(2)? as u8)),
        "nuc_node_set_attribute" => {
            let s = |i: usize| op.get(i).and_then(Value::as_str).map(str::to_owned).ok_or("attribute: no string");
            Ok(Op::Attribute(n(1)?, s(2)?, s(3)?))
        }
        "nuc_node_set_inline_mask" => Ok(Op::InlineMask(n(1)?, a(2)? as u64)),
        "nuc_node_set_display" => Ok(Op::Display(n(1)?, a(2)? as u8)),
        "nuc_document_root" => Ok(Op::DocumentRoot(n(1)?)),
        other => Err(format!("unknown op {other}")),
    }
}

pub fn decode_all(ops: &[Vec<Value>]) -> Result<Vec<Op>, String> {
    ops.iter().map(|o| decode(o)).collect()
}

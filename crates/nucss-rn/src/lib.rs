//! Lightweight CSS cascade, selector matching, variables, and computed style engine
//! for `@nucss/rn-lite` (no Taffy, no thread-local engine state).

#![deny(unsafe_code)]

pub mod engine;
pub mod ffi;
#[cfg(feature = "full")]
pub mod full;
pub mod motion;
pub mod motion_interp;
pub mod node;
pub mod patch;
pub mod resolve;
pub mod tree;

pub use engine::NucRnEngine;
pub use node::{ClassPool, ComponentKind, DirAttr, NodeFlags, RnNode};
pub use patch::{
    NUC_RN_ABI_VERSION, NUC_RN_ALL_SURFACES, NUC_RN_CAP_FULL, NUC_RN_CAP_IMPORTANT_MASKS,
    NUC_RN_CAP_LOGICAL_RTL, NUC_RN_CAP_MOTION, NUC_RN_CAP_VARS, NUC_RN_COLOR_ROLE_COUNT,
    NUC_RN_FRAME_FLAG_CONTENTS, NUC_RN_FRAME_FLAG_CSS_VIEW, NUC_RN_FRAME_FLAG_FORMS_VIEW,
    NUC_RN_FRAME_FLAG_HIDDEN, NUC_RN_FRAME_FLAG_OOF_HOISTED, NUC_RN_LAYOUT_FLAG_MEASURE_ONLY,
    NUC_RN_LAYOUT_FLAG_NONE, NUC_RN_MOTION_EVENT_ANIMATION_CANCEL,
    NUC_RN_MOTION_EVENT_ANIMATION_END, NUC_RN_MOTION_EVENT_ANIMATION_ITERATION,
    NUC_RN_MOTION_EVENT_ANIMATION_START, NUC_RN_MOTION_EVENT_NONE,
    NUC_RN_MOTION_EVENT_TRANSITION_CANCEL, NUC_RN_MOTION_EVENT_TRANSITION_END,
    NUC_RN_MOTION_EVENT_TRANSITION_RUN, NUC_RN_MOTION_EVENT_TRANSITION_START,
    NUC_RN_MOTION_FRAME_CSS_VIEW_LAYOUT, NUC_RN_MOTION_FRAME_CSS_VIEW_PAINT,
    NUC_RN_MOTION_FRAME_FINAL_SYNC, NUC_RN_MOTION_FRAME_LAYOUT, NUC_RN_MOTION_FRAME_VISUAL_ONLY,
    NUC_RN_PATCH_FLAG_FORMS_VIEW, NUC_RN_PATCH_FLAG_HAS_IMPORTANT, NUC_RN_PATCH_FLAG_HAS_MOTION,
    NUC_RN_RESET_MOTION_EMIT_CANCEL, NUC_RN_RESET_MOTION_SUBTREE, NUC_RN_SPACE_DEFINITE,
    NUC_RN_SPACE_MAX_CONTENT, NUC_RN_SPACE_MIN_CONTENT, NUC_RN_WAKE_EVERY_FRAME, NUC_RN_WAKE_OFF,
    NUC_RN_WAKE_ONCE, NucRnAttr, NucRnBoxShadow, NucRnCssViewMeta, NucRnDim, NucRnEnvironment,
    NucRnFilterOp, NucRnFrameCallback, NucRnImportantMasks, NucRnIslandResult, NucRnLayoutFrame,
    NucRnMeasureFn, NucRnMetrics, NucRnMotionEvent, NucRnMotionEventCallback,
    NucRnMotionFrameCallback, NucRnMotionSchedule, NucRnPatchCallback, NucRnSize, NucRnStylePatch,
    NucRnTextShadow, NucRnTransformOp, NucRnTransformOrigin, NucRnVarValue, ResolvedExtras,
    ResolvedStyle,
};

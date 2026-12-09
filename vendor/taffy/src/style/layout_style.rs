//! Compact immutable [`LayoutStyle`] with precomputed [`StyleFlags`] and pre-resolved pixel spacing.
//!
//! Unlike [`Style`], which stores all CSS Grid fields and raw `CompactLength` spacing inline (~552–560 B),
//! [`LayoutStyle`] packs the common flexbox/block/box-model fields into ~152–160 B, pre-resolves
//! constant-pixel `padding`, `border`, `margin`, and `gap`, and moves rare fields (CSS Grid, non-auto
//! `inset`, `aspect_ratio`, non-zero `scrollbar_width`, and percentage/`calc()` spacing) behind an
//! `Option<Box<RareStyle<S>>>`.
//!
//! `margin: auto` is represented via 4 bits in [`StyleFlags`] rather than allocating [`RareStyle`], so
//! common centering idioms like `margin: 0 auto` incur zero heap allocations.
//!
//! [`LayoutStyle`] is immutable by construction (all fields are private; instances are built from
//! [`Style`] via [`From`] / [`LayoutStyle::from_style`]), making stale flags impossible.

#[cfg(any(feature = "flexbox", feature = "grid", feature = "block_layout"))]
use super::AlignContent;
#[cfg(all(feature = "block_layout", not(any(feature = "flexbox", feature = "grid"))))]
use super::AlignItems;
#[cfg(any(feature = "flexbox", feature = "grid"))]
use super::{AlignItems, JustifyContent};
#[cfg(feature = "flexbox")]
use super::{AlignItemsKeyword, FlexDirection, FlexWrap, FlexboxContainerStyle, FlexboxItemStyle};
use super::{
    AlignSelf, BoxGenerationMode, BoxSizing, CalcHandle, CheapCloneStr, CompactLength, Contain, CoreStyle, Dimension,
    Direction, Display, LengthPercentage, LengthPercentageAuto, OofItemStyle, Overflow, Position, Style, StyleFlags,
};
#[cfg(feature = "block_layout")]
use super::{BlockContainerStyle, BlockItemStyle, TextAlign};
#[cfg(feature = "float_layout")]
use super::{Clear, Float};
#[cfg(feature = "grid")]
use super::{
    GenericGridTemplateComponent, GridAutoFlow, GridContainerStyle, GridItemStyle, GridPlacement, GridTemplateArea,
    GridTemplateAreas, GridTemplateComponent, GridTemplateRepetition, TrackSizingFunction,
};
#[cfg(feature = "grid")]
use crate::geometry::Line;
use crate::geometry::{Point, Rect, Size};
use crate::style_helpers::TaffyAuto as _;
use crate::sys::{Box, DefaultCheapStr};
#[cfg(feature = "grid")]
use crate::util::sys::GridTrackVec;
use crate::util::ResolveOrZero;

/// CSS Grid fields moved out of line into [`RareStyle`] so non-grid nodes pay zero inline bytes for them.
#[cfg(feature = "grid")]
#[derive(Clone, PartialEq, Debug)]
pub struct GridStyle<S: CheapCloneStr = DefaultCheapStr> {
    /// Defines the track sizing functions (heights) of the grid rows.
    pub grid_template_rows: GridTrackVec<GridTemplateComponent<S>>,
    /// Defines the track sizing functions (widths) of the grid columns.
    pub grid_template_columns: GridTrackVec<GridTemplateComponent<S>>,
    /// Defines the size of implicitly created rows.
    pub grid_auto_rows: GridTrackVec<TrackSizingFunction>,
    /// Defines the size of implicitly created columns.
    pub grid_auto_columns: GridTrackVec<TrackSizingFunction>,
    /// Controls how items get placed into the grid for auto-placed items.
    pub grid_auto_flow: GridAutoFlow,
    /// Defines the rectangular grid areas.
    pub grid_template_areas: Option<GridTemplateAreas<S>>,
    /// The named lines between the columns.
    pub grid_template_column_names: GridTrackVec<GridTrackVec<S>>,
    /// The named lines between the rows.
    pub grid_template_row_names: GridTrackVec<GridTrackVec<S>>,
    /// Defines which row in the grid the item should start and end at.
    pub grid_row: Line<GridPlacement<S>>,
    /// Defines which column in the grid the item should start and end at.
    pub grid_column: Line<GridPlacement<S>>,
}

#[cfg(feature = "grid")]
impl<S: CheapCloneStr> GridStyle<S> {
    /// Returns `true` if all grid properties are at their CSS initial/default values.
    #[inline]
    fn is_default(&self) -> bool {
        self.grid_template_rows.is_empty()
            && self.grid_template_columns.is_empty()
            && self.grid_auto_rows.is_empty()
            && self.grid_auto_columns.is_empty()
            && self.grid_auto_flow == GridAutoFlow::Row
            && self.grid_template_areas.is_none()
            && self.grid_template_column_names.is_empty()
            && self.grid_template_row_names.is_empty()
            && self.grid_row.start == GridPlacement::Auto
            && self.grid_row.end == GridPlacement::Auto
            && self.grid_column.start == GridPlacement::Auto
            && self.grid_column.end == GridPlacement::Auto
    }
}

#[cfg(feature = "grid")]
impl<S: CheapCloneStr> Default for GridStyle<S> {
    fn default() -> Self {
        Self {
            grid_template_rows: GridTrackVec::new(),
            grid_template_columns: GridTrackVec::new(),
            grid_auto_rows: GridTrackVec::new(),
            grid_auto_columns: GridTrackVec::new(),
            grid_auto_flow: GridAutoFlow::Row,
            grid_template_areas: None,
            grid_template_column_names: GridTrackVec::new(),
            grid_template_row_names: GridTrackVec::new(),
            grid_row: Line { start: GridPlacement::Auto, end: GridPlacement::Auto },
            grid_column: Line { start: GridPlacement::Auto, end: GridPlacement::Auto },
        }
    }
}

/// Infrequently used style fields stored behind `Option<Box<RareStyle<S>>>` on [`LayoutStyle`].
#[derive(Clone, PartialEq, Debug)]
pub struct RareStyle<S: CheapCloneStr = DefaultCheapStr> {
    /// CSS Grid container and item properties.
    #[cfg(feature = "grid")]
    pub grid: GridStyle<S>,
    /// Inset offsets (`left`, `right`, `top`, `bottom`).
    pub inset: Rect<LengthPercentageAuto>,
    /// Preferred aspect ratio (`width / height`).
    pub aspect_ratio: Option<f32>,
    /// Reserved scrollbar width in points.
    pub scrollbar_width: f32,
    /// Unresolved `padding` when any edge is a percentage or `calc()`.
    pub raw_padding: Option<Rect<LengthPercentage>>,
    /// Unresolved `border` when any edge is a percentage or `calc()`.
    pub raw_border: Option<Rect<LengthPercentage>>,
    /// Unresolved `margin` when any edge is a percentage or `calc()`.
    pub raw_margin: Option<Rect<LengthPercentageAuto>>,
    /// Unresolved `gap` when either axis is a percentage or `calc()`.
    #[cfg(any(feature = "flexbox", feature = "grid"))]
    pub raw_gap: Option<Size<LengthPercentage>>,
    /// Marker keeping the `S` type parameter valid when `grid` is disabled.
    pub dummy: core::marker::PhantomData<S>,
}

/// Compact, immutable CSS style representation (~152–160 B inline) with precomputed [`StyleFlags`]
/// and pre-resolved pixel spacing.
#[derive(Clone, PartialEq, Debug)]
pub struct LayoutStyle<S: CheapCloneStr = DefaultCheapStr> {
    /// Marker keeping `S` valid when `grid` is disabled.
    dummy: core::marker::PhantomData<S>,
    /// Precomputed invariant flags (also packs `box_sizing`, `direction`, `item_is_*`, and `margin: auto` bits).
    flags: StyleFlags,
    /// Layout mode (`Flex`, `Grid`, `Block`, `FlowRoot`, `None`).
    display: Display,
    /// Positioning scheme (`Static`, `Relative`, `Absolute`, `Fixed`, `Sticky`).
    position: Position,
    /// Overflow mode per axis.
    overflow: Point<Overflow>,
    /// Layout containment flags.
    contain: Contain,
    /// Legacy block text alignment.
    #[cfg(feature = "block_layout")]
    text_align: TextAlign,
    /// Flexbox main axis direction.
    #[cfg(feature = "flexbox")]
    flex_direction: FlexDirection,
    /// Flexbox wrapping mode.
    #[cfg(feature = "flexbox")]
    flex_wrap: FlexWrap,
    /// Minimum line count for balanced/multi-line flexbox containers.
    #[cfg(feature = "flexbox_balance")]
    flex_line_count: u16,
    /// CSS `float` property.
    #[cfg(feature = "float_layout")]
    float: Float,
    /// CSS `clear` property.
    #[cfg(feature = "float_layout")]
    clear: Clear,
    /// Container cross-axis item alignment.
    #[cfg(any(feature = "flexbox", feature = "grid"))]
    align_items: AlignItems,
    /// Item cross-axis self alignment.
    align_self: Option<AlignSelf>,
    /// Container inline-axis item alignment.
    #[cfg(any(feature = "grid", feature = "block_layout"))]
    justify_items: AlignItems,
    /// Item inline-axis self alignment.
    justify_self: Option<AlignSelf>,
    /// Container cross-axis line alignment.
    #[cfg(any(feature = "flexbox", feature = "grid", feature = "block_layout"))]
    align_content: AlignContent,
    /// Container main-axis content alignment.
    #[cfg(any(feature = "flexbox", feature = "grid"))]
    justify_content: JustifyContent,
    /// Flexbox item grow factor.
    #[cfg(feature = "flexbox")]
    flex_grow: f32,
    /// Flexbox item shrink factor.
    #[cfg(feature = "flexbox")]
    flex_shrink: f32,
    /// Pre-resolved `padding` in pixels (valid when `StyleFlags::SIMPLE_PADDING` is set).
    padding_px: Rect<f32>,
    /// Pre-resolved `border` in pixels (valid when `StyleFlags::SIMPLE_BORDER` is set).
    border_px: Rect<f32>,
    /// Pre-resolved `margin` in pixels (valid when `StyleFlags::SIMPLE_MARGIN` is set; `auto` edges store `0.0`).
    margin_px: Rect<f32>,
    /// Pre-resolved `gap` in pixels (valid when `StyleFlags::SIMPLE_GAP` is set).
    #[cfg(any(feature = "flexbox", feature = "grid"))]
    gap_px: Size<f32>,
    /// Preferred width and height.
    size: Size<Dimension>,
    /// Minimum width and height.
    min_size: Size<LengthPercentageAuto>,
    /// Maximum width and height.
    max_size: Size<LengthPercentageAuto>,
    /// Initial main-axis size for flex items.
    #[cfg(feature = "flexbox")]
    flex_basis: Dimension,
    /// Out-of-line storage for rare style properties (Grid, non-auto inset, aspect ratio,
    /// non-zero scrollbar width, and percentage/`calc()` spacing).
    rare: Option<Box<RareStyle<S>>>,
}

impl<S: CheapCloneStr> LayoutStyle<S> {
    /// The default [`LayoutStyle`], matching [`Style::DEFAULT`], usable in `const` contexts.
    pub const DEFAULT: Self = Self {
        dummy: core::marker::PhantomData,
        flags: StyleFlags::DEFAULT_STYLE_FLAGS,
        display: Display::DEFAULT,
        position: Position::Static,
        overflow: Point { x: Overflow::Visible, y: Overflow::Visible },
        contain: Contain::NONE,
        #[cfg(feature = "block_layout")]
        text_align: TextAlign::Auto,
        #[cfg(feature = "flexbox")]
        flex_direction: FlexDirection::Row,
        #[cfg(feature = "flexbox")]
        flex_wrap: FlexWrap::NoWrap,
        #[cfg(feature = "flexbox_balance")]
        flex_line_count: 1,
        #[cfg(feature = "float_layout")]
        float: Float::None,
        #[cfg(feature = "float_layout")]
        clear: Clear::None,
        #[cfg(any(feature = "flexbox", feature = "grid"))]
        align_items: AlignItems::NORMAL,
        align_self: None,
        #[cfg(any(feature = "grid", feature = "block_layout"))]
        justify_items: AlignItems::NORMAL,
        justify_self: None,
        #[cfg(any(feature = "flexbox", feature = "grid", feature = "block_layout"))]
        align_content: AlignContent::NORMAL,
        #[cfg(any(feature = "flexbox", feature = "grid"))]
        justify_content: JustifyContent::NORMAL,
        #[cfg(feature = "flexbox")]
        flex_grow: 0.0,
        #[cfg(feature = "flexbox")]
        flex_shrink: 1.0,
        padding_px: Rect::ZERO,
        border_px: Rect::ZERO,
        margin_px: Rect::ZERO,
        #[cfg(any(feature = "flexbox", feature = "grid"))]
        gap_px: Size::ZERO,
        size: Size::auto(),
        min_size: Size::auto(),
        max_size: Size::auto(),
        #[cfg(feature = "flexbox")]
        flex_basis: Dimension::AUTO,
        rare: None,
    };

    /// Construct a compact [`LayoutStyle`] by consuming a [`Style`].
    pub fn from_style(style: Style<S>) -> Self {
        let flags = StyleFlags::from_style(&style);
        let noop_calc = |_, _| 0.0;

        let simple_padding = flags.contains(StyleFlags::SIMPLE_PADDING);
        let simple_border = flags.contains(StyleFlags::SIMPLE_BORDER);
        let simple_margin = flags.contains(StyleFlags::SIMPLE_MARGIN);
        let simple_gap = flags.contains(StyleFlags::SIMPLE_GAP);

        // Compute pre-resolved pixel values using the exact same `resolve_or_zero` path as layout
        // so `-0.0` and `NaN` bit patterns match identically.
        let padding_px = if simple_padding { style.padding.resolve_or_zero(None, noop_calc) } else { Rect::ZERO };
        let border_px = if simple_border { style.border.resolve_or_zero(None, noop_calc) } else { Rect::ZERO };
        let margin_px = if simple_margin { style.margin.resolve_or_zero(None, noop_calc) } else { Rect::ZERO };
        #[cfg(any(feature = "flexbox", feature = "grid"))]
        let gap_px = if simple_gap { style.gap.resolve_or_zero(Size::NONE, noop_calc) } else { Size::ZERO };

        let has_non_auto_inset = !(style.inset.left.is_auto()
            && style.inset.right.is_auto()
            && style.inset.top.is_auto()
            && style.inset.bottom.is_auto());

        #[cfg(feature = "grid")]
        let grid_style = GridStyle {
            grid_template_rows: style.grid_template_rows,
            grid_template_columns: style.grid_template_columns,
            grid_auto_rows: style.grid_auto_rows,
            grid_auto_columns: style.grid_auto_columns,
            grid_auto_flow: style.grid_auto_flow,
            grid_template_areas: style.grid_template_areas,
            grid_template_column_names: style.grid_template_column_names,
            grid_template_row_names: style.grid_template_row_names,
            grid_row: style.grid_row,
            grid_column: style.grid_column,
        };
        #[cfg(feature = "grid")]
        let has_grid = !grid_style.is_default();
        #[cfg(not(feature = "grid"))]
        let has_grid = false;

        let needs_rare = has_grid
            || has_non_auto_inset
            || style.aspect_ratio.is_some()
            || style.scrollbar_width.to_bits() != 0
            || !simple_padding
            || !simple_border
            || !simple_margin
            || !simple_gap;

        let rare = if needs_rare {
            Some(Box::new(RareStyle {
                #[cfg(feature = "grid")]
                grid: grid_style,
                inset: style.inset,
                aspect_ratio: style.aspect_ratio,
                scrollbar_width: style.scrollbar_width,
                raw_padding: if simple_padding { None } else { Some(style.padding) },
                raw_border: if simple_border { None } else { Some(style.border) },
                raw_margin: if simple_margin { None } else { Some(style.margin) },
                #[cfg(any(feature = "flexbox", feature = "grid"))]
                raw_gap: if simple_gap { None } else { Some(style.gap) },
                dummy: core::marker::PhantomData,
            }))
        } else {
            None
        };

        Self {
            dummy: core::marker::PhantomData,
            flags,
            display: style.display,
            position: style.position,
            overflow: style.overflow,
            contain: style.contain,
            #[cfg(feature = "block_layout")]
            text_align: style.text_align,
            #[cfg(feature = "flexbox")]
            flex_direction: style.flex_direction,
            #[cfg(feature = "flexbox")]
            flex_wrap: style.flex_wrap,
            #[cfg(feature = "flexbox_balance")]
            flex_line_count: style.flex_line_count,
            #[cfg(feature = "float_layout")]
            float: style.float,
            #[cfg(feature = "float_layout")]
            clear: style.clear,
            #[cfg(any(feature = "flexbox", feature = "grid"))]
            align_items: style.align_items,
            align_self: style.align_self,
            #[cfg(any(feature = "grid", feature = "block_layout"))]
            justify_items: style.justify_items,
            justify_self: style.justify_self,
            #[cfg(any(feature = "flexbox", feature = "grid", feature = "block_layout"))]
            align_content: style.align_content,
            #[cfg(any(feature = "flexbox", feature = "grid"))]
            justify_content: style.justify_content,
            #[cfg(feature = "flexbox")]
            flex_grow: style.flex_grow,
            #[cfg(feature = "flexbox")]
            flex_shrink: style.flex_shrink,
            padding_px,
            border_px,
            margin_px,
            #[cfg(any(feature = "flexbox", feature = "grid"))]
            gap_px,
            size: style.size,
            min_size: style.min_size,
            max_size: style.max_size,
            #[cfg(feature = "flexbox")]
            flex_basis: style.flex_basis,
            rare,
        }
    }

    /// Construct a compact [`LayoutStyle`] from a borrowed [`Style`].
    pub fn from_style_ref(style: &Style<S>) -> Self {
        let flags = StyleFlags::from_style(style);
        let noop_calc = |_, _| 0.0;

        let simple_padding = flags.contains(StyleFlags::SIMPLE_PADDING);
        let simple_border = flags.contains(StyleFlags::SIMPLE_BORDER);
        let simple_margin = flags.contains(StyleFlags::SIMPLE_MARGIN);
        let simple_gap = flags.contains(StyleFlags::SIMPLE_GAP);

        let padding_px = if simple_padding { style.padding.resolve_or_zero(None, noop_calc) } else { Rect::ZERO };
        let border_px = if simple_border { style.border.resolve_or_zero(None, noop_calc) } else { Rect::ZERO };
        let margin_px = if simple_margin { style.margin.resolve_or_zero(None, noop_calc) } else { Rect::ZERO };
        #[cfg(any(feature = "flexbox", feature = "grid"))]
        let gap_px = if simple_gap { style.gap.resolve_or_zero(Size::NONE, noop_calc) } else { Size::ZERO };

        let has_non_auto_inset = !(style.inset.left.is_auto()
            && style.inset.right.is_auto()
            && style.inset.top.is_auto()
            && style.inset.bottom.is_auto());

        #[cfg(feature = "grid")]
        let has_grid = !(style.grid_template_rows.is_empty()
            && style.grid_template_columns.is_empty()
            && style.grid_auto_rows.is_empty()
            && style.grid_auto_columns.is_empty()
            && style.grid_auto_flow == GridAutoFlow::Row
            && style.grid_template_areas.is_none()
            && style.grid_template_column_names.is_empty()
            && style.grid_template_row_names.is_empty()
            && style.grid_row.start == GridPlacement::Auto
            && style.grid_row.end == GridPlacement::Auto
            && style.grid_column.start == GridPlacement::Auto
            && style.grid_column.end == GridPlacement::Auto);
        #[cfg(not(feature = "grid"))]
        let has_grid = false;

        let needs_rare = has_grid
            || has_non_auto_inset
            || style.aspect_ratio.is_some()
            || style.scrollbar_width.to_bits() != 0
            || !simple_padding
            || !simple_border
            || !simple_margin
            || !simple_gap;

        let rare = if needs_rare {
            Some(Box::new(RareStyle {
                #[cfg(feature = "grid")]
                grid: GridStyle {
                    grid_template_rows: style.grid_template_rows.clone(),
                    grid_template_columns: style.grid_template_columns.clone(),
                    grid_auto_rows: style.grid_auto_rows.clone(),
                    grid_auto_columns: style.grid_auto_columns.clone(),
                    grid_auto_flow: style.grid_auto_flow,
                    grid_template_areas: style.grid_template_areas.clone(),
                    grid_template_column_names: style.grid_template_column_names.clone(),
                    grid_template_row_names: style.grid_template_row_names.clone(),
                    grid_row: style.grid_row.clone(),
                    grid_column: style.grid_column.clone(),
                },
                inset: style.inset,
                aspect_ratio: style.aspect_ratio,
                scrollbar_width: style.scrollbar_width,
                raw_padding: if simple_padding { None } else { Some(style.padding) },
                raw_border: if simple_border { None } else { Some(style.border) },
                raw_margin: if simple_margin { None } else { Some(style.margin) },
                #[cfg(any(feature = "flexbox", feature = "grid"))]
                raw_gap: if simple_gap { None } else { Some(style.gap) },
                dummy: core::marker::PhantomData,
            }))
        } else {
            None
        };

        Self {
            dummy: core::marker::PhantomData,
            flags,
            display: style.display,
            position: style.position,
            overflow: style.overflow,
            contain: style.contain,
            #[cfg(feature = "block_layout")]
            text_align: style.text_align,
            #[cfg(feature = "flexbox")]
            flex_direction: style.flex_direction,
            #[cfg(feature = "flexbox")]
            flex_wrap: style.flex_wrap,
            #[cfg(feature = "flexbox_balance")]
            flex_line_count: style.flex_line_count,
            #[cfg(feature = "float_layout")]
            float: style.float,
            #[cfg(feature = "float_layout")]
            clear: style.clear,
            #[cfg(any(feature = "flexbox", feature = "grid"))]
            align_items: style.align_items,
            align_self: style.align_self,
            #[cfg(any(feature = "grid", feature = "block_layout"))]
            justify_items: style.justify_items,
            justify_self: style.justify_self,
            #[cfg(any(feature = "flexbox", feature = "grid", feature = "block_layout"))]
            align_content: style.align_content,
            #[cfg(any(feature = "flexbox", feature = "grid"))]
            justify_content: style.justify_content,
            #[cfg(feature = "flexbox")]
            flex_grow: style.flex_grow,
            #[cfg(feature = "flexbox")]
            flex_shrink: style.flex_shrink,
            padding_px,
            border_px,
            margin_px,
            #[cfg(any(feature = "flexbox", feature = "grid"))]
            gap_px,
            size: style.size,
            min_size: style.min_size,
            max_size: style.max_size,
            #[cfg(feature = "flexbox")]
            flex_basis: style.flex_basis,
            rare,
        }
    }

    /// Expand this [`LayoutStyle`] back into a full [`Style`] (for cold-path mutations or inspection).
    pub fn to_style(&self) -> Style<S> {
        #[cfg(feature = "grid")]
        let grid = self.rare.as_ref().map(|r| r.grid.clone()).unwrap_or_default();

        Style {
            dummy: core::marker::PhantomData,
            display: self.display,
            item_is_table: self.flags.contains(StyleFlags::ITEM_IS_TABLE),
            item_is_replaced: self.flags.contains(StyleFlags::ITEM_IS_REPLACED),
            item_is_compressible_replaced: self.flags.contains(StyleFlags::ITEM_IS_COMPRESSIBLE_REPLACED),
            box_sizing: self.box_sizing(),
            direction: self.direction(),
            overflow: self.overflow,
            scrollbar_width: self.scrollbar_width(),
            contain: self.contain,
            #[cfg(feature = "float_layout")]
            float: self.float,
            #[cfg(feature = "float_layout")]
            clear: self.clear,
            position: self.position,
            inset: self.inset(),
            size: self.size,
            min_size: self.min_size,
            max_size: self.max_size,
            aspect_ratio: self.aspect_ratio(),
            margin: self.margin(),
            padding: self.padding(),
            border: self.border(),
            #[cfg(any(feature = "flexbox", feature = "grid"))]
            align_items: self.align_items,
            align_self: self.align_self,
            #[cfg(any(feature = "grid", feature = "block_layout"))]
            justify_items: self.justify_items,
            justify_self: self.justify_self,
            #[cfg(any(feature = "flexbox", feature = "grid", feature = "block_layout"))]
            align_content: self.align_content,
            #[cfg(any(feature = "flexbox", feature = "grid"))]
            justify_content: self.justify_content,
            #[cfg(any(feature = "flexbox", feature = "grid"))]
            gap: self.raw_gap(),
            #[cfg(feature = "block_layout")]
            text_align: self.text_align,
            #[cfg(feature = "flexbox")]
            flex_direction: self.flex_direction,
            #[cfg(feature = "flexbox")]
            flex_wrap: self.flex_wrap,
            #[cfg(feature = "flexbox_balance")]
            flex_line_count: self.flex_line_count,
            #[cfg(feature = "flexbox")]
            flex_basis: self.flex_basis,
            #[cfg(feature = "flexbox")]
            flex_grow: self.flex_grow,
            #[cfg(feature = "flexbox")]
            flex_shrink: self.flex_shrink,
            #[cfg(feature = "grid")]
            grid_template_rows: grid.grid_template_rows,
            #[cfg(feature = "grid")]
            grid_template_columns: grid.grid_template_columns,
            #[cfg(feature = "grid")]
            grid_auto_rows: grid.grid_auto_rows,
            #[cfg(feature = "grid")]
            grid_auto_columns: grid.grid_auto_columns,
            #[cfg(feature = "grid")]
            grid_auto_flow: grid.grid_auto_flow,
            #[cfg(feature = "grid")]
            grid_template_areas: grid.grid_template_areas,
            #[cfg(feature = "grid")]
            grid_template_column_names: grid.grid_template_column_names,
            #[cfg(feature = "grid")]
            grid_template_row_names: grid.grid_template_row_names,
            #[cfg(feature = "grid")]
            grid_row: grid.grid_row,
            #[cfg(feature = "grid")]
            grid_column: grid.grid_column,
        }
    }

    /// Returns the `display` mode of this style.
    #[inline(always)]
    pub const fn display(&self) -> Display {
        self.display
    }

    /// Returns the precomputed [`StyleFlags`].
    #[inline(always)]
    pub const fn flags(&self) -> StyleFlags {
        self.flags
    }

    /// Returns `true` if out-of-line [`RareStyle`] storage was allocated for this style.
    #[inline(always)]
    pub const fn has_rare(&self) -> bool {
        self.rare.is_some()
    }

    /// Reconstruct raw `gap` from `gap_px` or `rare.raw_gap`.
    #[cfg(any(feature = "flexbox", feature = "grid"))]
    #[inline(always)]
    fn raw_gap(&self) -> Size<LengthPercentage> {
        if self.flags.contains(StyleFlags::SIMPLE_GAP) {
            Size {
                width: LengthPercentage::length(self.gap_px.width),
                height: LengthPercentage::length(self.gap_px.height),
            }
        } else {
            self.rare.as_ref().and_then(|r| r.raw_gap).unwrap_or(Size::zero())
        }
    }

    #[cfg(feature = "flexbox")]
    #[inline(always)]
    fn refresh_simple_flex_container(&mut self) {
        let on = (self.flags.bits() & (StyleFlags::FLEX_CONTAINER_REQ | StyleFlags::HAS_CONTAIN.bits()))
            == StyleFlags::FLEX_CONTAINER_REQ
            && self.flex_wrap == FlexWrap::NoWrap
            && !self.flex_direction.is_reverse()
            && self.align_items.keyword != AlignItemsKeyword::Baseline;
        self.flags = self.flags.with(StyleFlags::SIMPLE_FLEX_CONTAINER, on);
    }

    #[cfg(feature = "flexbox")]
    #[inline(always)]
    fn refresh_simple_flex_item(&mut self) {
        let on = (self.flags.bits() & (StyleFlags::FLEX_ITEM_REQ | StyleFlags::HAS_CONTAIN.bits()))
            == StyleFlags::FLEX_ITEM_REQ
            && self.display != Display::None
            && !self.position.is_out_of_flow()
            && self.align_self.map(|a| a.keyword != AlignItemsKeyword::Baseline).unwrap_or(true);
        self.flags = self.flags.with(StyleFlags::SIMPLE_FLEX_ITEM, on);
    }

    #[inline(always)]
    fn refresh_no_percent_width(&mut self) {
        #[inline(always)]
        fn is_len_or_auto(c: CompactLength) -> bool {
            matches!(c.tag(), CompactLength::LENGTH_TAG | CompactLength::AUTO_TAG)
        }
        let on = is_len_or_auto(self.size.width.into_raw())
            && is_len_or_auto(self.min_size.width.into_raw())
            && is_len_or_auto(self.max_size.width.into_raw());
        self.flags = self.flags.with(StyleFlags::NO_PERCENT_WIDTH, on);
    }

    #[inline(always)]
    fn refresh_no_percent_height(&mut self) {
        #[inline(always)]
        fn is_len_or_auto(c: CompactLength) -> bool {
            matches!(c.tag(), CompactLength::LENGTH_TAG | CompactLength::AUTO_TAG)
        }
        let on = is_len_or_auto(self.size.height.into_raw())
            && is_len_or_auto(self.min_size.height.into_raw())
            && is_len_or_auto(self.max_size.height.into_raw());
        self.flags = self.flags.with(StyleFlags::NO_PERCENT_HEIGHT, on);
    }

    #[cold]
    #[inline(never)]
    fn apply_prop_slow(&mut self, prop: LayoutProp) {
        let mut s = self.to_style();
        match prop {
            LayoutProp::Width(v) => s.size.width = v,
            LayoutProp::Height(v) => s.size.height = v,
            LayoutProp::MinWidth(v) => s.min_size.width = v,
            LayoutProp::MaxWidth(v) => s.max_size.width = v,
            LayoutProp::MinHeight(v) => s.min_size.height = v,
            LayoutProp::MaxHeight(v) => s.max_size.height = v,
            LayoutProp::AspectRatio(v) => s.aspect_ratio = v,
            #[cfg(feature = "flexbox")]
            LayoutProp::FlexGrow(v) => s.flex_grow = v,
            #[cfg(feature = "flexbox")]
            LayoutProp::FlexShrink(v) => s.flex_shrink = v,
            #[cfg(feature = "flexbox")]
            LayoutProp::FlexBasis(v) => s.flex_basis = v,
            #[cfg(feature = "flexbox")]
            LayoutProp::FlexDirection(v) => s.flex_direction = v,
            #[cfg(feature = "flexbox")]
            LayoutProp::FlexWrap(v) => s.flex_wrap = v,
            #[cfg(any(feature = "flexbox", feature = "grid"))]
            LayoutProp::RowGap(v) => s.gap.height = v,
            #[cfg(any(feature = "flexbox", feature = "grid"))]
            LayoutProp::ColumnGap(v) => s.gap.width = v,
            #[cfg(any(feature = "flexbox", feature = "grid"))]
            LayoutProp::JustifyContent(v) => s.justify_content = v,
            #[cfg(any(feature = "flexbox", feature = "grid"))]
            LayoutProp::AlignItems(v) => s.align_items = v,
            LayoutProp::AlignSelf(v) => s.align_self = v,
            LayoutProp::Position(v) => s.position = v,
            LayoutProp::Display(v) => s.display = v,
            LayoutProp::Overflow(v) => s.overflow = v,
            LayoutProp::Inset(edge, v) => *edge.select_mut(&mut s.inset) = v,
            LayoutProp::Margin(edge, v) => *edge.select_mut(&mut s.margin) = v,
            LayoutProp::Padding(edge, v) => *edge.select_mut(&mut s.padding) = v,
            LayoutProp::Border(edge, v) => *edge.select_mut(&mut s.border) = v,
        }
        *self = Self::from_style(s);
    }

    /// Atomically apply a single property change while keeping [`StyleFlags`], pre-resolved pixel
    /// spacing, and [`RareStyle`] bit-identical to rebuilding via [`Self::from_style`].
    ///
    /// Common constant-pixel / enum updates run in place without materializing a full [`Style`];
    /// percentage, `calc()`, keyword, `margin: auto`, `inset`, and `aspect_ratio` updates fall
    /// back to rebuilding from [`Style`].
    #[inline]
    pub fn apply_prop(&mut self, prop: LayoutProp) {
        #[inline(always)]
        fn is_len(c: CompactLength) -> bool {
            c.tag() == CompactLength::LENGTH_TAG
        }
        #[inline(always)]
        fn is_len_or_auto(c: CompactLength) -> bool {
            matches!(c.tag(), CompactLength::LENGTH_TAG | CompactLength::AUTO_TAG)
        }
        let noop_calc = |_, _| 0.0;
        let clean_dims = self.flags.contains(StyleFlags::NO_CALC.union(StyleFlags::NO_KEYWORDS));

        match prop {
            LayoutProp::Width(v) if clean_dims && is_len_or_auto(v.into_raw()) => {
                self.size.width = v;
                self.refresh_no_percent_width();
            }
            LayoutProp::Height(v) if clean_dims && is_len_or_auto(v.into_raw()) => {
                self.size.height = v;
                self.refresh_no_percent_height();
            }
            LayoutProp::MinWidth(v) if clean_dims && is_len_or_auto(v.into_raw()) => {
                self.min_size.width = v;
                self.refresh_no_percent_width();
            }
            LayoutProp::MaxWidth(v) if clean_dims && is_len_or_auto(v.into_raw()) => {
                self.max_size.width = v;
                self.refresh_no_percent_width();
            }
            LayoutProp::MinHeight(v) if clean_dims && is_len_or_auto(v.into_raw()) => {
                self.min_size.height = v;
                self.refresh_no_percent_height();
            }
            LayoutProp::MaxHeight(v) if clean_dims && is_len_or_auto(v.into_raw()) => {
                self.max_size.height = v;
                self.refresh_no_percent_height();
            }
            #[cfg(feature = "flexbox")]
            LayoutProp::FlexGrow(v) => self.flex_grow = v,
            #[cfg(feature = "flexbox")]
            LayoutProp::FlexShrink(v) => self.flex_shrink = v,
            #[cfg(feature = "flexbox")]
            LayoutProp::FlexBasis(v) if clean_dims && is_len_or_auto(v.into_raw()) => {
                self.flex_basis = v;
            }
            #[cfg(feature = "flexbox")]
            LayoutProp::FlexDirection(v) => {
                self.flex_direction = v;
                self.refresh_simple_flex_container();
            }
            #[cfg(feature = "flexbox")]
            LayoutProp::FlexWrap(v) => {
                self.flex_wrap = v;
                self.refresh_simple_flex_container();
            }
            #[cfg(any(feature = "flexbox", feature = "grid"))]
            LayoutProp::RowGap(v) if self.flags.contains(StyleFlags::SIMPLE_GAP) && is_len(v.into_raw()) => {
                self.gap_px.height = v.resolve_or_zero(None, noop_calc);
            }
            #[cfg(any(feature = "flexbox", feature = "grid"))]
            LayoutProp::ColumnGap(v) if self.flags.contains(StyleFlags::SIMPLE_GAP) && is_len(v.into_raw()) => {
                self.gap_px.width = v.resolve_or_zero(None, noop_calc);
            }
            #[cfg(any(feature = "flexbox", feature = "grid"))]
            LayoutProp::JustifyContent(v) => self.justify_content = v,
            #[cfg(any(feature = "flexbox", feature = "grid"))]
            LayoutProp::AlignItems(v) => {
                self.align_items = v;
                #[cfg(feature = "flexbox")]
                self.refresh_simple_flex_container();
            }
            LayoutProp::AlignSelf(v) => {
                self.align_self = v;
                #[cfg(feature = "flexbox")]
                self.refresh_simple_flex_item();
            }
            LayoutProp::Display(v) => {
                self.display = v;
                #[cfg(feature = "flexbox")]
                self.refresh_simple_flex_item();
            }
            LayoutProp::Overflow(v) => {
                self.overflow = v;
                let scroll = v.x.is_scroll_container() || v.y.is_scroll_container();
                self.flags = self.flags.with(StyleFlags::IS_SCROLL_CONTAINER, scroll);
            }
            LayoutProp::Position(v) if self.rare.is_none() => {
                self.position = v;
                #[cfg(feature = "flexbox")]
                self.refresh_simple_flex_item();
            }
            LayoutProp::Padding(edge, v) if self.flags.contains(StyleFlags::SIMPLE_PADDING) && is_len(v.into_raw()) => {
                *edge.select_mut(&mut self.padding_px) = v.resolve_or_zero(None, noop_calc);
            }
            LayoutProp::Border(edge, v) if self.flags.contains(StyleFlags::SIMPLE_BORDER) && is_len(v.into_raw()) => {
                *edge.select_mut(&mut self.border_px) = v.resolve_or_zero(None, noop_calc);
            }
            LayoutProp::Margin(edge, v)
                if self.flags.contains(StyleFlags::SIMPLE_MARGIN.union(StyleFlags::NO_AUTO_MARGIN))
                    && is_len(v.into_raw()) =>
            {
                *edge.select_mut(&mut self.margin_px) = v.resolve_or_zero(None, noop_calc);
            }
            other => self.apply_prop_slow(other),
        }

        #[cfg(debug_assertions)]
        debug_assert_eq!(
            *self,
            Self::from_style(self.to_style()),
            "LayoutStyle::apply_prop diverged from LayoutStyle::from_style"
        );
    }
}

/// Physical edge selector for [`LayoutProp`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum LayoutEdge {
    /// Left edge
    Left,
    /// Right edge
    Right,
    /// Top edge
    Top,
    /// Bottom edge
    Bottom,
}

impl LayoutEdge {
    #[inline(always)]
    fn select_mut<T>(self, rect: &mut Rect<T>) -> &mut T {
        match self {
            Self::Left => &mut rect.left,
            Self::Right => &mut rect.right,
            Self::Top => &mut rect.top,
            Self::Bottom => &mut rect.bottom,
        }
    }
}

/// Single-property update applied atomically via [`LayoutStyle::apply_prop`].
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum LayoutProp {
    /// Preferred width
    Width(Dimension),
    /// Preferred height
    Height(Dimension),
    /// Minimum width
    MinWidth(LengthPercentageAuto),
    /// Maximum width
    MaxWidth(LengthPercentageAuto),
    /// Minimum height
    MinHeight(LengthPercentageAuto),
    /// Maximum height
    MaxHeight(LengthPercentageAuto),
    /// Preferred aspect ratio
    AspectRatio(Option<f32>),
    /// Flexbox grow factor
    #[cfg(feature = "flexbox")]
    FlexGrow(f32),
    /// Flexbox shrink factor
    #[cfg(feature = "flexbox")]
    FlexShrink(f32),
    /// Flexbox initial main size
    #[cfg(feature = "flexbox")]
    FlexBasis(Dimension),
    /// Flexbox main-axis direction
    #[cfg(feature = "flexbox")]
    FlexDirection(FlexDirection),
    /// Flexbox wrap mode
    #[cfg(feature = "flexbox")]
    FlexWrap(FlexWrap),
    /// Row gap
    #[cfg(any(feature = "flexbox", feature = "grid"))]
    RowGap(LengthPercentage),
    /// Column gap
    #[cfg(any(feature = "flexbox", feature = "grid"))]
    ColumnGap(LengthPercentage),
    /// Main-axis content justification
    #[cfg(any(feature = "flexbox", feature = "grid"))]
    JustifyContent(JustifyContent),
    /// Container cross-axis item alignment
    #[cfg(any(feature = "flexbox", feature = "grid"))]
    AlignItems(AlignItems),
    /// Item cross-axis self alignment
    AlignSelf(Option<AlignSelf>),
    /// Positioning scheme
    Position(Position),
    /// Layout display mode
    Display(Display),
    /// Overflow per axis
    Overflow(Point<Overflow>),
    /// Inset offset on one edge
    Inset(LayoutEdge, LengthPercentageAuto),
    /// Margin on one edge
    Margin(LayoutEdge, LengthPercentageAuto),
    /// Padding on one edge
    Padding(LayoutEdge, LengthPercentage),
    /// Border width on one edge
    Border(LayoutEdge, LengthPercentage),
}

impl<S: CheapCloneStr> Default for LayoutStyle<S> {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl<S: CheapCloneStr> From<Style<S>> for LayoutStyle<S> {
    #[inline]
    fn from(style: Style<S>) -> Self {
        Self::from_style(style)
    }
}

impl<S: CheapCloneStr> From<&Style<S>> for LayoutStyle<S> {
    #[inline]
    fn from(style: &Style<S>) -> Self {
        Self::from_style_ref(style)
    }
}

impl<S: CheapCloneStr> From<&LayoutStyle<S>> for Style<S> {
    #[inline]
    fn from(style: &LayoutStyle<S>) -> Self {
        style.to_style()
    }
}

impl<S: CheapCloneStr> From<LayoutStyle<S>> for Style<S> {
    #[inline]
    fn from(style: LayoutStyle<S>) -> Self {
        style.to_style()
    }
}

impl<S: CheapCloneStr> CoreStyle for LayoutStyle<S> {
    type CustomIdent = S;

    #[inline(always)]
    fn box_generation_mode(&self) -> BoxGenerationMode {
        match self.display {
            Display::None => BoxGenerationMode::None,
            _ => BoxGenerationMode::Normal,
        }
    }
    #[inline(always)]
    #[cfg(feature = "block_layout")]
    fn is_block(&self) -> bool {
        matches!(self.display, Display::Block)
    }
    #[inline(always)]
    fn is_compressible_replaced(&self) -> bool {
        self.flags.intersects(StyleFlags::ITEM_IS_REPLACED.union(StyleFlags::ITEM_IS_COMPRESSIBLE_REPLACED))
    }
    #[inline(always)]
    fn is_replaced(&self) -> bool {
        self.flags.contains(StyleFlags::ITEM_IS_REPLACED)
    }
    #[inline(always)]
    fn box_sizing(&self) -> BoxSizing {
        if self.flags.contains(StyleFlags::IS_BORDER_BOX) {
            BoxSizing::BorderBox
        } else {
            BoxSizing::ContentBox
        }
    }
    #[inline(always)]
    fn direction(&self) -> Direction {
        if self.flags.contains(StyleFlags::IS_LTR) {
            Direction::Ltr
        } else {
            Direction::Rtl
        }
    }
    #[inline(always)]
    fn overflow(&self) -> Point<Overflow> {
        self.overflow
    }
    #[inline(always)]
    fn scrollbar_width(&self) -> f32 {
        match self.rare.as_ref() {
            Some(rare) => rare.scrollbar_width,
            None => 0.0,
        }
    }
    #[inline(always)]
    fn position(&self) -> Position {
        self.position
    }
    #[inline(always)]
    fn inset(&self) -> Rect<LengthPercentageAuto> {
        match self.rare.as_ref() {
            Some(rare) => rare.inset,
            None => Rect::auto(),
        }
    }
    #[inline(always)]
    fn size(&self) -> Size<Dimension> {
        self.size
    }
    #[inline(always)]
    fn min_size(&self) -> Size<LengthPercentageAuto> {
        self.min_size
    }
    #[inline(always)]
    fn max_size(&self) -> Size<LengthPercentageAuto> {
        self.max_size
    }
    #[inline(always)]
    fn aspect_ratio(&self) -> Option<f32> {
        match self.rare.as_ref() {
            Some(rare) => rare.aspect_ratio,
            None => None,
        }
    }
    #[inline(always)]
    fn margin(&self) -> Rect<LengthPercentageAuto> {
        if self.flags.contains(StyleFlags::SIMPLE_MARGIN) {
            if self.flags.contains(StyleFlags::NO_AUTO_MARGIN) {
                self.margin_px.map(LengthPercentageAuto::length)
            } else {
                Rect {
                    left: if self.flags.contains(StyleFlags::MARGIN_AUTO_L) {
                        LengthPercentageAuto::AUTO
                    } else {
                        LengthPercentageAuto::length(self.margin_px.left)
                    },
                    right: if self.flags.contains(StyleFlags::MARGIN_AUTO_R) {
                        LengthPercentageAuto::AUTO
                    } else {
                        LengthPercentageAuto::length(self.margin_px.right)
                    },
                    top: if self.flags.contains(StyleFlags::MARGIN_AUTO_T) {
                        LengthPercentageAuto::AUTO
                    } else {
                        LengthPercentageAuto::length(self.margin_px.top)
                    },
                    bottom: if self.flags.contains(StyleFlags::MARGIN_AUTO_B) {
                        LengthPercentageAuto::AUTO
                    } else {
                        LengthPercentageAuto::length(self.margin_px.bottom)
                    },
                }
            }
        } else {
            self.rare.as_ref().and_then(|r| r.raw_margin).unwrap_or(Rect::zero())
        }
    }
    #[inline(always)]
    fn padding(&self) -> Rect<LengthPercentage> {
        if self.flags.contains(StyleFlags::SIMPLE_PADDING) {
            self.padding_px.map(LengthPercentage::length)
        } else {
            self.rare.as_ref().and_then(|r| r.raw_padding).unwrap_or(Rect::zero())
        }
    }
    #[inline(always)]
    fn border(&self) -> Rect<LengthPercentage> {
        if self.flags.contains(StyleFlags::SIMPLE_BORDER) {
            self.border_px.map(LengthPercentage::length)
        } else {
            self.rare.as_ref().and_then(|r| r.raw_border).unwrap_or(Rect::zero())
        }
    }
    #[inline(always)]
    fn contain(&self) -> Contain {
        self.contain
    }
    #[inline(always)]
    fn has_precomputed_flags(&self) -> bool {
        true
    }

    #[inline(always)]
    fn style_flags(&self) -> StyleFlags {
        self.flags
    }
    #[inline(always)]
    fn resolved_padding(&self, parent_width: Option<f32>, calc: impl Fn(CalcHandle, f32) -> f32) -> Rect<f32> {
        if self.flags.contains(StyleFlags::SIMPLE_PADDING) {
            self.padding_px
        } else {
            self.padding().resolve_or_zero(parent_width, calc)
        }
    }
    #[inline(always)]
    fn resolved_border(&self, parent_width: Option<f32>, calc: impl Fn(CalcHandle, f32) -> f32) -> Rect<f32> {
        if self.flags.contains(StyleFlags::SIMPLE_BORDER) {
            self.border_px
        } else {
            self.border().resolve_or_zero(parent_width, calc)
        }
    }
    #[inline(always)]
    fn resolved_margin(&self, parent_width: Option<f32>, calc: impl Fn(CalcHandle, f32) -> f32) -> Rect<f32> {
        if self.flags.contains(StyleFlags::SIMPLE_MARGIN) {
            self.margin_px
        } else {
            self.margin().resolve_or_zero(parent_width, calc)
        }
    }
}

impl<S: CheapCloneStr> OofItemStyle for LayoutStyle<S> {
    #[inline(always)]
    fn align_self(&self) -> Option<AlignSelf> {
        self.align_self
    }
    #[inline(always)]
    fn justify_self(&self) -> Option<AlignSelf> {
        self.justify_self
    }
    #[inline(always)]
    fn is_table(&self) -> bool {
        self.flags.contains(StyleFlags::ITEM_IS_TABLE)
    }
    #[cfg(feature = "grid")]
    #[inline(always)]
    fn grid_row(&self) -> Line<GridPlacement<S>> {
        match self.rare.as_ref() {
            Some(rare) => rare.grid.grid_row.clone(),
            None => Line { start: GridPlacement::Auto, end: GridPlacement::Auto },
        }
    }
    #[cfg(feature = "grid")]
    #[inline(always)]
    fn grid_column(&self) -> Line<GridPlacement<S>> {
        match self.rare.as_ref() {
            Some(rare) => rare.grid.grid_column.clone(),
            None => Line { start: GridPlacement::Auto, end: GridPlacement::Auto },
        }
    }
}

#[cfg(feature = "block_layout")]
impl<S: CheapCloneStr> BlockContainerStyle for LayoutStyle<S> {
    #[inline(always)]
    fn text_align(&self) -> TextAlign {
        self.text_align
    }
    #[inline(always)]
    fn align_content(&self) -> AlignContent {
        self.align_content
    }
    #[inline(always)]
    fn justify_items(&self) -> AlignItems {
        self.justify_items
    }
}

#[cfg(feature = "block_layout")]
impl<S: CheapCloneStr> BlockItemStyle for LayoutStyle<S> {
    #[inline(always)]
    fn is_table(&self) -> bool {
        self.flags.contains(StyleFlags::ITEM_IS_TABLE)
    }
    #[inline(always)]
    fn align_self(&self) -> Option<AlignSelf> {
        self.align_self
    }
    #[inline(always)]
    fn justify_self(&self) -> Option<AlignSelf> {
        self.justify_self
    }
    #[inline(always)]
    fn align_content(&self) -> AlignContent {
        self.align_content
    }
    #[cfg(feature = "float_layout")]
    #[inline(always)]
    fn float(&self) -> Float {
        self.float
    }
    #[cfg(feature = "float_layout")]
    #[inline(always)]
    fn clear(&self) -> Clear {
        self.clear
    }
}

#[cfg(feature = "flexbox")]
impl<S: CheapCloneStr> FlexboxContainerStyle for LayoutStyle<S> {
    #[inline(always)]
    fn flex_direction(&self) -> FlexDirection {
        self.flex_direction
    }
    #[inline(always)]
    fn flex_wrap(&self) -> FlexWrap {
        self.flex_wrap
    }
    #[cfg(feature = "flexbox_balance")]
    #[inline(always)]
    fn flex_line_count(&self) -> u16 {
        self.flex_line_count
    }
    #[inline(always)]
    fn gap(&self) -> Size<LengthPercentage> {
        self.raw_gap()
    }
    #[inline(always)]
    fn resolved_gap(&self, inner_size: Size<Option<f32>>, calc: impl Fn(CalcHandle, f32) -> f32) -> Size<f32> {
        if self.flags.contains(StyleFlags::SIMPLE_GAP) {
            self.gap_px
        } else {
            self.raw_gap().resolve_or_zero(inner_size, calc)
        }
    }
    #[inline(always)]
    fn align_content(&self) -> AlignContent {
        self.align_content
    }
    #[inline(always)]
    fn align_items(&self) -> AlignItems {
        self.align_items
    }
    #[inline(always)]
    fn justify_content(&self) -> JustifyContent {
        self.justify_content
    }
}

#[cfg(feature = "flexbox")]
impl<S: CheapCloneStr> FlexboxItemStyle for LayoutStyle<S> {
    #[inline(always)]
    fn flex_basis(&self) -> Dimension {
        self.flex_basis
    }
    #[inline(always)]
    fn flex_grow(&self) -> f32 {
        self.flex_grow
    }
    #[inline(always)]
    fn flex_shrink(&self) -> f32 {
        self.flex_shrink
    }
    #[inline(always)]
    fn align_self(&self) -> Option<AlignSelf> {
        self.align_self
    }
}

#[cfg(feature = "grid")]
impl<S: CheapCloneStr> GridContainerStyle for LayoutStyle<S> {
    type Repetition<'a>
        = &'a GridTemplateRepetition<S>
    where
        Self: 'a;

    type TemplateTrackList<'a>
        = core::iter::Map<
        core::slice::Iter<'a, GridTemplateComponent<S>>,
        fn(&'a GridTemplateComponent<S>) -> GenericGridTemplateComponent<S, &'a GridTemplateRepetition<S>>,
    >
    where
        Self: 'a;

    type AutoTrackList<'a>
        = core::iter::Copied<core::slice::Iter<'a, TrackSizingFunction>>
    where
        Self: 'a;

    type TemplateLineNames<'a>
        = core::iter::Map<core::slice::Iter<'a, GridTrackVec<S>>, fn(&GridTrackVec<S>) -> core::slice::Iter<'_, S>>
    where
        Self: 'a;

    type GridTemplateAreas<'a>
        = core::iter::Cloned<core::slice::Iter<'a, GridTemplateArea<S>>>
    where
        Self: 'a;

    #[inline(always)]
    fn grid_template_rows(&self) -> Option<Self::TemplateTrackList<'_>> {
        let slice: &[GridTemplateComponent<S>] =
            self.rare.as_ref().map(|r| r.grid.grid_template_rows.as_slice()).unwrap_or(&[]);
        Some(slice.iter().map(|c| c.as_component_ref()))
    }
    #[inline(always)]
    fn grid_template_columns(&self) -> Option<Self::TemplateTrackList<'_>> {
        let slice: &[GridTemplateComponent<S>] =
            self.rare.as_ref().map(|r| r.grid.grid_template_columns.as_slice()).unwrap_or(&[]);
        Some(slice.iter().map(|c| c.as_component_ref()))
    }
    #[inline(always)]
    fn grid_auto_rows(&self) -> Self::AutoTrackList<'_> {
        let slice: &[TrackSizingFunction] = self.rare.as_ref().map(|r| r.grid.grid_auto_rows.as_slice()).unwrap_or(&[]);
        slice.iter().copied()
    }
    #[inline(always)]
    fn grid_auto_columns(&self) -> Self::AutoTrackList<'_> {
        let slice: &[TrackSizingFunction] =
            self.rare.as_ref().map(|r| r.grid.grid_auto_columns.as_slice()).unwrap_or(&[]);
        slice.iter().copied()
    }
    #[inline(always)]
    fn grid_auto_flow(&self) -> GridAutoFlow {
        self.rare.as_ref().map(|r| r.grid.grid_auto_flow).unwrap_or(GridAutoFlow::Row)
    }
    #[inline(always)]
    fn gap(&self) -> Size<LengthPercentage> {
        self.raw_gap()
    }
    #[inline(always)]
    fn align_content(&self) -> AlignContent {
        self.align_content
    }
    #[inline(always)]
    fn justify_content(&self) -> JustifyContent {
        self.justify_content
    }
    #[inline(always)]
    fn align_items(&self) -> AlignItems {
        self.align_items
    }
    #[inline(always)]
    fn justify_items(&self) -> AlignItems {
        self.justify_items
    }
    #[inline(always)]
    fn grid_template_areas(&self) -> Option<Self::GridTemplateAreas<'_>> {
        self.rare
            .as_ref()
            .and_then(|r| r.grid.grid_template_areas.as_ref())
            .map(|template| template.areas.iter().cloned())
    }
    #[inline(always)]
    fn grid_template_area_row_count(&self) -> u16 {
        self.rare.as_ref().and_then(|r| r.grid.grid_template_areas.as_ref()).map(|t| t.row_count).unwrap_or(0)
    }
    #[inline(always)]
    fn grid_template_area_column_count(&self) -> u16 {
        self.rare.as_ref().and_then(|r| r.grid.grid_template_areas.as_ref()).map(|t| t.column_count).unwrap_or(0)
    }
    #[inline(always)]
    fn grid_template_column_names(&self) -> Option<Self::TemplateLineNames<'_>> {
        let slice: &[GridTrackVec<S>] =
            self.rare.as_ref().map(|r| r.grid.grid_template_column_names.as_slice()).unwrap_or(&[]);
        Some(slice.iter().map(|names| names.iter()))
    }
    #[inline(always)]
    fn grid_template_row_names(&self) -> Option<Self::TemplateLineNames<'_>> {
        let slice: &[GridTrackVec<S>] =
            self.rare.as_ref().map(|r| r.grid.grid_template_row_names.as_slice()).unwrap_or(&[]);
        Some(slice.iter().map(|names| names.iter()))
    }
}

#[cfg(feature = "grid")]
impl<S: CheapCloneStr> GridItemStyle for LayoutStyle<S> {
    #[inline(always)]
    fn grid_row(&self) -> Line<GridPlacement<S>> {
        match self.rare.as_ref() {
            Some(rare) => rare.grid.grid_row.clone(),
            None => Line { start: GridPlacement::Auto, end: GridPlacement::Auto },
        }
    }
    #[inline(always)]
    fn grid_column(&self) -> Line<GridPlacement<S>> {
        match self.rare.as_ref() {
            Some(rare) => rare.grid.grid_column.clone(),
            None => Line { start: GridPlacement::Auto, end: GridPlacement::Auto },
        }
    }
    #[inline(always)]
    fn align_self(&self) -> Option<AlignSelf> {
        self.align_self
    }
    #[inline(always)]
    fn justify_self(&self) -> Option<AlignSelf> {
        self.justify_self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style_helpers::{length, percent};

    #[test]
    fn layout_style_size_stays_compact() {
        let sz = core::mem::size_of::<LayoutStyle<crate::sys::String>>();
        #[cfg(all(feature = "flexbox_balance", feature = "float_layout"))]
        assert_eq!(sz, 160, "LayoutStyle<String> with default features should be 160 bytes");
        assert!(sz <= 176, "LayoutStyle<String> grew to {sz} bytes (budget <= 176)");
    }

    #[test]
    fn default_matches_style_default() {
        let from_default = LayoutStyle::<crate::sys::String>::from(&Style::DEFAULT);
        assert_eq!(LayoutStyle::DEFAULT, from_default);
        assert!(!from_default.has_rare());
        assert_eq!(
            LayoutStyle::<crate::sys::String>::DEFAULT.style_flags(),
            Style::<crate::sys::String>::DEFAULT.style_flags()
        );
        assert_eq!(from_default.to_style(), Style::DEFAULT);
    }

    #[test]
    fn margin_auto_does_not_allocate_rare() {
        let style: Style = Style {
            margin: Rect {
                left: LengthPercentageAuto::auto(),
                right: LengthPercentageAuto::auto(),
                top: LengthPercentageAuto::length(8.0),
                bottom: LengthPercentageAuto::length(12.0),
            },
            padding: Rect::length(10.0),
            border: Rect::length(1.0),
            ..Style::DEFAULT
        };
        let compact = LayoutStyle::from(&style);
        assert!(!compact.has_rare(), "margin: auto must not allocate RareStyle");
        assert!(compact.style_flags().contains(StyleFlags::SIMPLE_MARGIN));
        assert!(!compact.style_flags().contains(StyleFlags::NO_AUTO_MARGIN));
        assert!(compact.style_flags().contains(StyleFlags::MARGIN_AUTO_L));
        assert!(compact.style_flags().contains(StyleFlags::MARGIN_AUTO_R));
        assert!(!compact.style_flags().contains(StyleFlags::MARGIN_AUTO_T));
        assert!(!compact.style_flags().contains(StyleFlags::MARGIN_AUTO_B));
        assert_eq!(compact.margin(), style.margin);
        assert_eq!(compact.resolved_margin(Some(200.0), |_, _| 0.0), Rect::new(0.0, 0.0, 8.0, 12.0));
        assert_eq!(compact.to_style(), style);
    }

    #[test]
    fn no_percent_height_strict_check() {
        let check = |h: Dimension, min_h: LengthPercentageAuto, max_h: LengthPercentageAuto, expect_no_pct: bool| {
            let mut s: Style = Style::DEFAULT;
            s.size.height = h;
            s.min_size.height = min_h;
            s.max_size.height = max_h;
            let ls = LayoutStyle::from(&s);
            assert_eq!(ls.style_flags().contains(StyleFlags::NO_PERCENT_HEIGHT), expect_no_pct);
            assert_eq!(s.style_flags().contains(StyleFlags::NO_PERCENT_HEIGHT), expect_no_pct);
        };
        check(Dimension::auto(), LengthPercentageAuto::auto(), LengthPercentageAuto::auto(), true);
        check(length(100.0), length(10.0), length(200.0), true);
        check(percent(0.5), LengthPercentageAuto::auto(), LengthPercentageAuto::auto(), false);
        check(Dimension::auto(), percent(0.2), LengthPercentageAuto::auto(), false);
        check(Dimension::auto(), LengthPercentageAuto::auto(), percent(0.8), false);
        check(Dimension::stretch(), LengthPercentageAuto::auto(), LengthPercentageAuto::auto(), false);
        check(Dimension::min_content(), LengthPercentageAuto::auto(), LengthPercentageAuto::auto(), false);
        check(Dimension::max_content(), LengthPercentageAuto::auto(), LengthPercentageAuto::auto(), false);
        check(Dimension::fit_content(), LengthPercentageAuto::auto(), LengthPercentageAuto::auto(), false);
    }

    #[test]
    fn negative_zero_and_nan_bit_parity() {
        let style: Style = Style {
            padding: Rect {
                left: LengthPercentage::length(-0.0),
                right: LengthPercentage::length(0.0),
                top: LengthPercentage::length(f32::NAN),
                bottom: LengthPercentage::length(4.5),
            },
            border: Rect::length(-0.0),
            margin: Rect {
                left: LengthPercentageAuto::length(-0.0),
                right: LengthPercentageAuto::auto(),
                top: LengthPercentageAuto::length(3.0),
                bottom: LengthPercentageAuto::length(-2.0),
            },
            gap: Size { width: LengthPercentage::length(-0.0), height: LengthPercentage::length(5.0) },
            ..Style::DEFAULT
        };
        let compact = LayoutStyle::from(&style);
        assert!(!compact.has_rare());

        let sp = style.resolved_padding(Some(100.0), |_, _| 0.0);
        let cp = compact.resolved_padding(Some(100.0), |_, _| 0.0);
        assert_eq!(sp.left.to_bits(), cp.left.to_bits());
        assert_eq!(sp.right.to_bits(), cp.right.to_bits());
        assert!(sp.top.is_nan() && cp.top.is_nan());
        assert_eq!(sp.bottom.to_bits(), cp.bottom.to_bits());

        let sb = style.resolved_border(Some(100.0), |_, _| 0.0);
        let cb = compact.resolved_border(Some(100.0), |_, _| 0.0);
        assert_eq!(sb.left.to_bits(), cb.left.to_bits());

        let sm = style.resolved_margin(Some(100.0), |_, _| 0.0);
        let cm = compact.resolved_margin(Some(100.0), |_, _| 0.0);
        assert_eq!(sm.left.to_bits(), cm.left.to_bits());
        assert_eq!(sm.right.to_bits(), cm.right.to_bits());

        let sg = style.resolved_gap(Size::new(100.0, 200.0), |_, _| 0.0);
        let cg = compact.resolved_gap(Size::new(100.0, 200.0), |_, _| 0.0);
        assert_eq!(sg.width.to_bits(), cg.width.to_bits());
        assert_eq!(sg.height.to_bits(), cg.height.to_bits());
    }

    #[test]
    fn reference_blanket_impls_forward_fast_methods() {
        let style: Style = Style {
            padding: Rect::length(7.0),
            border: Rect::length(2.0),
            margin: Rect::length(5.0),
            gap: Size { width: length(8.0), height: length(12.0) },
            ..Style::DEFAULT
        };
        let compact = LayoutStyle::from(&style);
        let compact_ref: &LayoutStyle = &compact;
        let compact_ref_ref: &&LayoutStyle = &compact_ref;

        assert_eq!(CoreStyle::style_flags(&compact_ref_ref), compact.style_flags());
        assert_eq!(
            CoreStyle::resolved_padding(&compact_ref_ref, Some(100.0), |_, _| 0.0),
            Rect::new(7.0, 7.0, 7.0, 7.0)
        );
        assert_eq!(
            CoreStyle::resolved_border(&compact_ref_ref, Some(100.0), |_, _| 0.0),
            Rect::new(2.0, 2.0, 2.0, 2.0)
        );
        assert_eq!(
            CoreStyle::resolved_margin(&compact_ref_ref, Some(100.0), |_, _| 0.0),
            Rect::new(5.0, 5.0, 5.0, 5.0)
        );
        assert_eq!(
            FlexboxContainerStyle::resolved_gap(&compact_ref_ref, Size::new(100.0, 100.0), |_, _| 0.0),
            Size { width: 8.0, height: 12.0 }
        );

        let style_ref: &Style = &style;
        assert_eq!(CoreStyle::style_flags(&style_ref), style.style_flags());
    }

    #[test]
    fn parity_with_style_across_rare_and_common_properties() {
        let mut s: Style = Style {
            display: Display::Flex,
            item_is_table: true,
            item_is_replaced: true,
            item_is_compressible_replaced: true,
            box_sizing: BoxSizing::ContentBox,
            direction: Direction::Rtl,
            overflow: Point { x: Overflow::Hidden, y: Overflow::Scroll },
            scrollbar_width: 15.0,
            contain: Contain::CONTENT,
            position: Position::Relative,
            inset: Rect {
                left: length(10.0),
                right: percent(0.1),
                top: LengthPercentageAuto::auto(),
                bottom: length(4.0),
            },
            size: Size { width: length(120.0), height: percent(0.5) },
            min_size: Size { width: length(20.0), height: LengthPercentageAuto::auto() },
            max_size: Size { width: percent(0.9), height: length(300.0) },
            aspect_ratio: Some(1.5),
            margin: Rect {
                left: percent(0.05),
                right: LengthPercentageAuto::auto(),
                top: length(4.0),
                bottom: length(6.0),
            },
            padding: Rect { left: length(8.0), right: percent(0.1), top: length(4.0), bottom: length(2.0) },
            border: Rect { left: length(1.0), right: length(2.0), top: length(3.0), bottom: length(4.0) },
            align_items: AlignItems::CENTER,
            align_self: Some(AlignSelf::FLEX_END),
            justify_items: AlignItems::END,
            justify_self: Some(AlignSelf::START),
            align_content: AlignContent::SPACE_BETWEEN,
            justify_content: JustifyContent::SPACE_AROUND,
            gap: Size { width: percent(0.02), height: length(16.0) },
            text_align: TextAlign::LegacyCenter,
            flex_direction: FlexDirection::ColumnReverse,
            flex_wrap: FlexWrap::WrapReverse,
            flex_grow: 2.0,
            flex_shrink: 0.5,
            flex_basis: length(80.0),
            ..Style::DEFAULT
        };
        #[cfg(feature = "grid")]
        {
            s.grid_auto_flow = GridAutoFlow::ColumnDense;
            s.grid_row = Line { start: GridPlacement::Line(1.into()), end: GridPlacement::Span(2) };
            s.grid_column = Line { start: GridPlacement::Line(2.into()), end: GridPlacement::Auto };
        }

        let compact = LayoutStyle::from(&s);
        assert!(compact.has_rare());
        assert_eq!(compact.style_flags(), s.style_flags());
        assert_eq!(compact.to_style(), s);
        assert_eq!(compact.resolved_padding(Some(200.0), |_, _| 0.0), s.resolved_padding(Some(200.0), |_, _| 0.0));
        assert_eq!(compact.resolved_border(Some(200.0), |_, _| 0.0), s.resolved_border(Some(200.0), |_, _| 0.0));
        assert_eq!(compact.resolved_margin(Some(200.0), |_, _| 0.0), s.resolved_margin(Some(200.0), |_, _| 0.0));
        assert_eq!(
            compact.resolved_gap(Size::new(200.0, 100.0), |_, _| 0.0),
            s.resolved_gap(Size::new(200.0, 100.0), |_, _| 0.0)
        );
    }

    #[cfg(feature = "taffy_tree")]
    #[test]
    fn layout_parity_style_vs_layout_style() {
        use crate::compute::{compute_flexbox_layout, compute_leaf_layout, compute_root_layout};
        use crate::tree::{
            Cache, Layout, LayoutFlexboxContainer, LayoutInput, LayoutOutput, LayoutPartialTree, NodeId,
            TraversePartialTree, TraverseTree,
        };
        use crate::CacheTree;

        struct CompactTree {
            styles: crate::sys::Vec<LayoutStyle>,
            children: crate::sys::Vec<crate::sys::Vec<NodeId>>,
            layouts: crate::sys::Vec<Layout>,
            caches: crate::sys::Vec<Cache>,
        }

        impl TraversePartialTree for CompactTree {
            type ChildIter<'a> = core::iter::Copied<core::slice::Iter<'a, NodeId>>;
            fn child_ids(&self, id: NodeId) -> Self::ChildIter<'_> {
                self.children[usize::from(id)].iter().copied()
            }
            fn child_count(&self, id: NodeId) -> usize {
                self.children[usize::from(id)].len()
            }
            fn get_child_id(&self, id: NodeId, idx: usize) -> NodeId {
                self.children[usize::from(id)][idx]
            }
        }
        impl TraverseTree for CompactTree {}
        impl LayoutPartialTree for CompactTree {
            type CoreContainerStyle<'a> = &'a LayoutStyle;
            type CustomIdent = crate::sys::DefaultCheapStr;
            fn get_core_container_style(&self, id: NodeId) -> Self::CoreContainerStyle<'_> {
                &self.styles[usize::from(id)]
            }
            fn set_unrounded_layout(&mut self, id: NodeId, layout: &Layout) {
                self.layouts[usize::from(id)] = *layout;
            }
            fn compute_child_layout(&mut self, id: NodeId, inputs: LayoutInput) -> LayoutOutput {
                if self.children[usize::from(id)].is_empty() {
                    let style = self.styles[usize::from(id)].clone();
                    compute_leaf_layout(
                        inputs,
                        &style,
                        |_, _| 0.0,
                        |known, _| Size { width: known.width.unwrap_or(40.0), height: known.height.unwrap_or(20.0) },
                    )
                } else {
                    compute_flexbox_layout(self, id, inputs)
                }
            }
        }
        impl LayoutFlexboxContainer for CompactTree {
            type FlexboxContainerStyle<'a> = &'a LayoutStyle;
            type FlexboxItemStyle<'a> = &'a LayoutStyle;
            fn get_flexbox_container_style(&self, id: NodeId) -> Self::FlexboxContainerStyle<'_> {
                &self.styles[usize::from(id)]
            }
            fn get_flexbox_child_style(&self, id: NodeId) -> Self::FlexboxItemStyle<'_> {
                &self.styles[usize::from(id)]
            }
        }
        impl CacheTree for CompactTree {
            fn cache_get(&self, id: NodeId, inputs: &LayoutInput) -> Option<LayoutOutput> {
                self.caches[usize::from(id)].get(inputs)
            }
            fn cache_store(&mut self, id: NodeId, inputs: &LayoutInput, output: LayoutOutput) {
                self.caches[usize::from(id)].store(inputs, output);
            }
            fn cache_clear(&mut self, id: NodeId) {
                self.caches[usize::from(id)].clear();
            }
        }
        impl crate::tree::LayoutContainingBlock for CompactTree {
            type OofItemStyle<'a> = &'a LayoutStyle;
            fn get_oof_item_style(&self, id: NodeId) -> Self::OofItemStyle<'_> {
                &self.styles[usize::from(id)]
            }
            fn add_hoisted_children(&mut self, _id: NodeId, _children: &[NodeId]) {}
            fn clear_hoisted_children(&mut self, _id: NodeId) {}
        }

        let styles = [
            Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                size: Size { width: length(320.0), height: Dimension::auto() },
                padding: Rect::length(12.0),
                border: Rect::length(1.0),
                gap: Size { width: length(4.0), height: length(8.0) },
                ..Style::DEFAULT
            },
            Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Row,
                padding: Rect::length(8.0),
                margin: Rect {
                    left: LengthPercentageAuto::auto(),
                    right: LengthPercentageAuto::auto(),
                    top: length(4.0),
                    bottom: length(4.0),
                },
                gap: Size { width: length(6.0), height: length(0.0) },
                ..Style::DEFAULT
            },
            Style { size: Size { width: length(50.0), height: length(30.0) }, ..Style::DEFAULT },
            Style { flex_grow: 1.0, padding: Rect::length(4.0), ..Style::DEFAULT },
        ];

        // Reference via TaffyTree<Style>
        let mut ref_tree: crate::TaffyTree<()> = crate::TaffyTree::new();
        ref_tree.disable_rounding();
        let r2 = ref_tree.new_leaf(styles[2].clone()).unwrap();
        let r3 = ref_tree.new_leaf(styles[3].clone()).unwrap();
        let r1 = ref_tree.new_with_children(styles[1].clone(), &[r2, r3]).unwrap();
        let r0 = ref_tree.new_with_children(styles[0].clone(), &[r1]).unwrap();
        ref_tree
            .compute_layout_with_measure(
                r0,
                Size { width: crate::AvailableSpace::Definite(320.0), height: crate::AvailableSpace::MaxContent },
                |inputs, _, _, style| {
                    compute_leaf_layout(
                        inputs,
                        style,
                        |_, _| 0.0,
                        |known, _| Size { width: known.width.unwrap_or(40.0), height: known.height.unwrap_or(20.0) },
                    )
                },
            )
            .unwrap();

        // Compact via LayoutStyle
        let mut ctree = CompactTree {
            styles: styles.iter().map(LayoutStyle::from).collect(),
            children: crate::sys::Vec::from([
                crate::sys::Vec::from([NodeId::from(1u64)]),
                crate::sys::Vec::from([NodeId::from(2u64), NodeId::from(3u64)]),
                crate::sys::Vec::new(),
                crate::sys::Vec::new(),
            ]),
            layouts: crate::sys::Vec::from([Layout::new(); 4]),
            caches: crate::sys::Vec::from([Cache::new(), Cache::new(), Cache::new(), Cache::new()]),
        };
        assert!(ctree.styles.iter().all(|s| !s.has_rare()));
        compute_root_layout(
            &mut ctree,
            NodeId::from(0u64),
            Size { width: crate::AvailableSpace::Definite(320.0), height: crate::AvailableSpace::MaxContent },
        );

        for (idx, rnode) in [r0, r1, r2, r3].into_iter().enumerate() {
            let rl = ref_tree.layout(rnode).unwrap();
            let cl = &ctree.layouts[idx];
            assert_eq!(cl.location.x.to_bits(), rl.location.x.to_bits(), "node {idx} x");
            assert_eq!(cl.location.y.to_bits(), rl.location.y.to_bits(), "node {idx} y");
            assert_eq!(cl.size.width.to_bits(), rl.size.width.to_bits(), "node {idx} w");
            assert_eq!(cl.size.height.to_bits(), rl.size.height.to_bits(), "node {idx} h");
        }
    }
}

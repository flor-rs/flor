use crate::view::control_state::ControlState;

use crate::view::resolver::layout::{Layout, LayoutKey, LayoutResolver};
use crate::view::resolver::shared::extract_bracket_value;

use crate::view::resolver::{Unit, UnitResolver};
#[cfg(feature = "layout-grid")]
use taffy::style_helpers::TaffyGridLine;
#[cfg(feature = "layout-block")]
use taffy::TextAlign;
#[cfg(any(feature = "layout-flex", feature = "layout-grid"))]
use taffy::{AlignContent, AlignItems, AlignSelf, JustifyContent};
use taffy::{
    BoxSizing, Dimension, Display, LengthPercentage, LengthPercentageAuto, Overflow, Point,
    Position, Rect, Size,
};
#[cfg(feature = "layout-flex")]
use taffy::{FlexDirection, FlexWrap};
#[cfg(feature = "layout-grid")]
use taffy::{GridAutoFlow, GridPlacement, Line};

type UnitLp = (LengthPercentage, Unit);
type UnitLpa = (LengthPercentageAuto, Unit);
type UnitDim = (Dimension, Unit);

#[derive(Default)]
#[allow(dead_code)] // Fields may be unused depending on feature flags
pub(crate) struct LayoutAccumulator {
    updates: Vec<(LayoutKey, Layout)>,

    // Padding
    pl: Option<UnitLp>,
    pr: Option<UnitLp>,
    pt: Option<UnitLp>,
    pb: Option<UnitLp>,

    // Margin
    ml: Option<UnitLpa>,
    mr: Option<UnitLpa>,
    mt: Option<UnitLpa>,
    mb: Option<UnitLpa>,

    // Inset
    il: Option<UnitLpa>,
    ir: Option<UnitLpa>,
    it: Option<UnitLpa>,
    ib: Option<UnitLpa>,

    // Border
    bd_l: Option<UnitLp>,
    bd_r: Option<UnitLp>,
    bd_t: Option<UnitLp>,
    bd_b: Option<UnitLp>,

    // Size
    w: Option<UnitDim>,
    h: Option<UnitDim>,
    min_w: Option<UnitDim>,
    min_h: Option<UnitDim>,
    max_w: Option<UnitDim>,
    max_h: Option<UnitDim>,

    // Gap
    #[cfg(any(feature = "layout-flex", feature = "layout-grid"))]
    gap_w: Option<UnitLp>,
    #[cfg(any(feature = "layout-flex", feature = "layout-grid"))]
    gap_h: Option<UnitLp>,

    // Overflow
    of_x: Option<Overflow>,
    of_y: Option<Overflow>,

    // Grid Lines
    #[cfg(feature = "layout-grid")]
    row_start: Option<GridPlacement>,
    #[cfg(feature = "layout-grid")]
    row_end: Option<GridPlacement>,
    #[cfg(feature = "layout-grid")]
    col_start: Option<GridPlacement>,
    #[cfg(feature = "layout-grid")]
    col_end: Option<GridPlacement>,
}

impl LayoutAccumulator {
    pub(crate) fn parse(&mut self, class: &str, cfg: &UnitResolver) {
        let class = class.trim();
        if class.is_empty() {
            return;
        }

        // Specific prefixes first

        // === Padding (Specific) ===
        if let Some(suffix) = class.strip_prefix("pl-") {
            if let Some(v) = cfg.resolve_lp_unit(suffix) {
                self.pl = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("pr-") {
            if let Some(v) = cfg.resolve_lp_unit(suffix) {
                self.pr = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("pt-") {
            if let Some(v) = cfg.resolve_lp_unit(suffix) {
                self.pt = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("pb-") {
            if let Some(v) = cfg.resolve_lp_unit(suffix) {
                self.pb = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("px-") {
            if let Some(v) = cfg.resolve_lp_unit(suffix) {
                self.pl = Some(v);
                self.pr = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("py-") {
            if let Some(v) = cfg.resolve_lp_unit(suffix) {
                self.pt = Some(v);
                self.pb = Some(v);
                return;
            }
        }
        // === Padding (Generic) ===
        if let Some(suffix) = class.strip_prefix("p-") {
            if let Some(v) = cfg.resolve_lp_unit(suffix) {
                self.pl = Some(v);
                self.pr = Some(v);
                self.pt = Some(v);
                self.pb = Some(v);
                return;
            }
        }

        // === Margin (Specific) ===
        if let Some(suffix) = class.strip_prefix("ml-") {
            if let Some(v) = cfg.resolve_lpa_unit(suffix) {
                self.ml = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("mr-") {
            if let Some(v) = cfg.resolve_lpa_unit(suffix) {
                self.mr = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("mt-") {
            if let Some(v) = cfg.resolve_lpa_unit(suffix) {
                self.mt = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("mb-") {
            if let Some(v) = cfg.resolve_lpa_unit(suffix) {
                self.mb = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("mx-") {
            if let Some(v) = cfg.resolve_lpa_unit(suffix) {
                self.ml = Some(v);
                self.mr = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("my-") {
            if let Some(v) = cfg.resolve_lpa_unit(suffix) {
                self.mt = Some(v);
                self.mb = Some(v);
                return;
            }
        }
        // === Margin (Generic) ===
        if let Some(suffix) = class.strip_prefix("m-") {
            if let Some(v) = cfg.resolve_lpa_unit(suffix) {
                self.ml = Some(v);
                self.mr = Some(v);
                self.mt = Some(v);
                self.mb = Some(v);
                return;
            }
        }

        // === Inset (Specific) ===
        if let Some(suffix) = class.strip_prefix("left-") {
            if let Some(v) = cfg.resolve_lpa_unit(suffix) {
                self.il = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("right-") {
            if let Some(v) = cfg.resolve_lpa_unit(suffix) {
                self.ir = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("top-") {
            if let Some(v) = cfg.resolve_lpa_unit(suffix) {
                self.it = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("bottom-") {
            if let Some(v) = cfg.resolve_lpa_unit(suffix) {
                self.ib = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("inset-x-") {
            if let Some(v) = cfg.resolve_lpa_unit(suffix) {
                self.il = Some(v);
                self.ir = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("inset-y-") {
            if let Some(v) = cfg.resolve_lpa_unit(suffix) {
                self.it = Some(v);
                self.ib = Some(v);
                return;
            }
        }
        // === Inset (Generic) ===
        if let Some(suffix) = class.strip_prefix("inset-") {
            if let Some(v) = cfg.resolve_lpa_unit(suffix) {
                self.il = Some(v);
                self.ir = Some(v);
                self.it = Some(v);
                self.ib = Some(v);
                return;
            }
        }

        // === Border ===
        if let Some(suffix) = class.strip_prefix("border-l-") {
            if let Some(v) = cfg.resolve_lp_unit(suffix) {
                self.bd_l = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("border-r-") {
            if let Some(v) = cfg.resolve_lp_unit(suffix) {
                self.bd_r = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("border-t-") {
            if let Some(v) = cfg.resolve_lp_unit(suffix) {
                self.bd_t = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("border-b-") {
            if let Some(v) = cfg.resolve_lp_unit(suffix) {
                self.bd_b = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("border-x-") {
            if let Some(v) = cfg.resolve_lp_unit(suffix) {
                self.bd_l = Some(v);
                self.bd_r = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("border-y-") {
            if let Some(v) = cfg.resolve_lp_unit(suffix) {
                self.bd_t = Some(v);
                self.bd_b = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("border-") {
            if let Some(v) = cfg.resolve_lp_unit(suffix) {
                self.bd_l = Some(v);
                self.bd_r = Some(v);
                self.bd_t = Some(v);
                self.bd_b = Some(v);
                return;
            }
        }
        if class == "border" {
            self.bd_l = Some((LengthPercentage::Length(1.0), Unit::default()));
            self.bd_r = Some((LengthPercentage::Length(1.0), Unit::default()));
            self.bd_t = Some((LengthPercentage::Length(1.0), Unit::default()));
            self.bd_b = Some((LengthPercentage::Length(1.0), Unit::default()));
            return;
        }

        // === Sizing ===
        if let Some(suffix) = class.strip_prefix("w-") {
            if suffix == "screen" {
                self.w = Some((Dimension::Length(100.0), Unit::Vw));
                return;
            }
            if let Some(v) = cfg.resolve_dim_unit(suffix) {
                self.w = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("h-") {
            if suffix == "screen" {
                self.h = Some((Dimension::Length(100.0), Unit::Vh));
                return;
            }
            if let Some(v) = cfg.resolve_dim_unit(suffix) {
                self.h = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("min-w-") {
            if suffix == "screen" {
                self.min_w = Some((Dimension::Length(100.0), Unit::Vw));
                return;
            }
            if let Some(v) = cfg.resolve_dim_unit(suffix) {
                self.min_w = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("min-h-") {
            if suffix == "screen" {
                self.min_h = Some((Dimension::Length(100.0), Unit::Vh));
                return;
            }
            if let Some(v) = cfg.resolve_dim_unit(suffix) {
                self.min_h = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("max-w-") {
            if suffix == "screen" {
                self.max_w = Some((Dimension::Length(100.0), Unit::Vw));
                return;
            }
            if let Some(v) = cfg.resolve_dim_unit(suffix) {
                self.max_w = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("max-h-") {
            if suffix == "screen" {
                self.max_h = Some((Dimension::Length(100.0), Unit::Vh));
                return;
            }
            if let Some(v) = cfg.resolve_dim_unit(suffix) {
                self.max_h = Some(v);
                return;
            }
        }
        if let Some(suffix) = class.strip_prefix("size-") {
            if suffix == "screen" {
                self.w = Some((Dimension::Length(100.0), Unit::Vw));
                self.h = Some((Dimension::Length(100.0), Unit::Vh));
                return;
            }
            if let Some(v) = cfg.resolve_dim_unit(suffix) {
                self.w = Some(v);
                self.h = Some(v);
                return;
            }
        }

        // === Gap ===
        #[cfg(any(feature = "layout-flex", feature = "layout-grid"))]
        {
            if let Some(suffix) = class.strip_prefix("gap-x-") {
                if let Some(v) = cfg.resolve_lp_unit(suffix) {
                    self.gap_w = Some(v);
                    return;
                }
            }
            if let Some(suffix) = class.strip_prefix("gap-y-") {
                if let Some(v) = cfg.resolve_lp_unit(suffix) {
                    self.gap_h = Some(v);
                    return;
                }
            }
            if let Some(suffix) = class.strip_prefix("gap-") {
                if let Some(v) = cfg.resolve_lp_unit(suffix) {
                    self.gap_w = Some(v);
                    self.gap_h = Some(v);
                    return;
                }
            }
        }

        // === Overflow ===
        if let Some(suffix) = class.strip_prefix("overflow-x-") {
            match suffix {
                "visible" => self.of_x = Some(Overflow::Visible),
                "hidden" => self.of_x = Some(Overflow::Hidden),
                "clip" => self.of_x = Some(Overflow::Clip),
                "scroll" => self.of_x = Some(Overflow::Scroll),
                _ => {}
            }
            return;
        }
        if let Some(suffix) = class.strip_prefix("overflow-y-") {
            match suffix {
                "visible" => self.of_y = Some(Overflow::Visible),
                "hidden" => self.of_y = Some(Overflow::Hidden),
                "clip" => self.of_y = Some(Overflow::Clip),
                "scroll" => self.of_y = Some(Overflow::Scroll),
                _ => {}
            }
            return;
        }
        if let Some(suffix) = class.strip_prefix("overflow-") {
            match suffix {
                "visible" => {
                    self.of_x = Some(Overflow::Visible);
                    self.of_y = Some(Overflow::Visible);
                }
                "hidden" => {
                    self.of_x = Some(Overflow::Hidden);
                    self.of_y = Some(Overflow::Hidden);
                }
                "clip" => {
                    self.of_x = Some(Overflow::Clip);
                    self.of_y = Some(Overflow::Clip);
                }
                "scroll" => {
                    self.of_x = Some(Overflow::Scroll);
                    self.of_y = Some(Overflow::Scroll);
                }
                _ => {}
            }
            return;
        }

        // === Grid Logic ===
        #[cfg(feature = "layout-grid")]
        {
            // Row/Col Start/End
            if let Some(suffix) = class.strip_prefix("row-start-") {
                if let Some(v) = extract_bracket_value(suffix)
                    .and_then(|s| s.parse::<i16>().ok())
                    .or_else(|| suffix.parse::<i16>().ok())
                {
                    self.row_start = Some(GridPlacement::from_line_index(v));
                    return;
                }
            }
            if let Some(suffix) = class.strip_prefix("row-end-") {
                if let Some(v) = extract_bracket_value(suffix)
                    .and_then(|s| s.parse::<i16>().ok())
                    .or_else(|| suffix.parse::<i16>().ok())
                {
                    self.row_end = Some(GridPlacement::from_line_index(v));
                    return;
                }
            }
            if let Some(suffix) = class.strip_prefix("col-start-") {
                if let Some(v) = extract_bracket_value(suffix)
                    .and_then(|s| s.parse::<i16>().ok())
                    .or_else(|| suffix.parse::<i16>().ok())
                {
                    self.col_start = Some(GridPlacement::from_line_index(v));
                    return;
                }
            }
            if let Some(suffix) = class.strip_prefix("col-end-") {
                if let Some(v) = extract_bracket_value(suffix)
                    .and_then(|s| s.parse::<i16>().ok())
                    .or_else(|| suffix.parse::<i16>().ok())
                {
                    self.col_end = Some(GridPlacement::from_line_index(v));
                    return;
                }
            }
            // Spans (set end to Span)
            if let Some(suffix) = class.strip_prefix("row-span-") {
                if let Some(v) = extract_bracket_value(suffix)
                    .and_then(|s| s.parse::<u16>().ok())
                    .or_else(|| suffix.parse::<u16>().ok())
                {
                    self.row_end = Some(GridPlacement::Span(v));
                    return;
                }
            }
            if let Some(suffix) = class.strip_prefix("col-span-") {
                if let Some(v) = extract_bracket_value(suffix)
                    .and_then(|s| s.parse::<u16>().ok())
                    .or_else(|| suffix.parse::<u16>().ok())
                {
                    self.col_end = Some(GridPlacement::Span(v));
                    return;
                }
            }
            // Auto Flow
            match class {
                "grid-flow-row" => {
                    self.updates.push((
                        LayoutKey::GridAutoFlow,
                        Layout::GridAutoFlow(GridAutoFlow::Row),
                    ));
                    return;
                }
                "grid-flow-col" => {
                    self.updates.push((
                        LayoutKey::GridAutoFlow,
                        Layout::GridAutoFlow(GridAutoFlow::Column),
                    ));
                    return;
                }
                "grid-flow-row-dense" => {
                    self.updates.push((
                        LayoutKey::GridAutoFlow,
                        Layout::GridAutoFlow(GridAutoFlow::RowDense),
                    ));
                    return;
                }
                "grid-flow-col-dense" => {
                    self.updates.push((
                        LayoutKey::GridAutoFlow,
                        Layout::GridAutoFlow(GridAutoFlow::ColumnDense),
                    ));
                    return;
                }
                _ => {}
            }
            // Justify Items
            match class {
                "justify-items-start" => {
                    self.updates.push((
                        LayoutKey::JustifyItems,
                        Layout::JustifyItems(AlignItems::Start),
                    ));
                    return;
                }
                "justify-items-end" => {
                    self.updates.push((
                        LayoutKey::JustifyItems,
                        Layout::JustifyItems(AlignItems::End),
                    ));
                    return;
                }
                "justify-items-center" => {
                    self.updates.push((
                        LayoutKey::JustifyItems,
                        Layout::JustifyItems(AlignItems::Center),
                    ));
                    return;
                }
                "justify-items-stretch" => {
                    self.updates.push((
                        LayoutKey::JustifyItems,
                        Layout::JustifyItems(AlignItems::Stretch),
                    ));
                    return;
                }
                _ => {}
            }
            // Justify Self
            match class {
                "justify-self-start" => {
                    self.updates.push((
                        LayoutKey::JustifySelf,
                        Layout::JustifySelf(AlignSelf::Start),
                    ));
                    return;
                }
                "justify-self-end" => {
                    self.updates
                        .push((LayoutKey::JustifySelf, Layout::JustifySelf(AlignSelf::End)));
                    return;
                }
                "justify-self-center" => {
                    self.updates.push((
                        LayoutKey::JustifySelf,
                        Layout::JustifySelf(AlignSelf::Center),
                    ));
                    return;
                }
                "justify-self-stretch" => {
                    self.updates.push((
                        LayoutKey::JustifySelf,
                        Layout::JustifySelf(AlignSelf::Stretch),
                    ));
                    return;
                }
                _ => {}
            }
        }

        // === Atomic Matches ===
        match class {
            #[cfg(feature = "layout-flex")]
            "flex" => self
                .updates
                .push((LayoutKey::Display, Layout::Display(Display::Flex))),
            #[cfg(feature = "layout-block")]
            "block" => self
                .updates
                .push((LayoutKey::Display, Layout::Display(Display::Block))),
            #[cfg(feature = "layout-grid")]
            "grid" => self
                .updates
                .push((LayoutKey::Display, Layout::Display(Display::Grid))),
            "hidden" => self
                .updates
                .push((LayoutKey::Display, Layout::Display(Display::None))),
            "box-border" => self.updates.push((
                LayoutKey::BoxSizing,
                Layout::BoxSizing(BoxSizing::BorderBox),
            )),
            "box-content" => self.updates.push((
                LayoutKey::BoxSizing,
                Layout::BoxSizing(BoxSizing::ContentBox),
            )),
            "relative" => self
                .updates
                .push((LayoutKey::Position, Layout::Position(Position::Relative))),
            "absolute" => self
                .updates
                .push((LayoutKey::Position, Layout::Position(Position::Absolute))),
            #[cfg(feature = "layout-flex")]
            "flex-row" => self.updates.push((
                LayoutKey::FlexDirection,
                Layout::FlexDirection(FlexDirection::Row),
            )),
            #[cfg(feature = "layout-flex")]
            "flex-row-reverse" => self.updates.push((
                LayoutKey::FlexDirection,
                Layout::FlexDirection(FlexDirection::RowReverse),
            )),
            #[cfg(feature = "layout-flex")]
            "flex-col" => self.updates.push((
                LayoutKey::FlexDirection,
                Layout::FlexDirection(FlexDirection::Column),
            )),
            #[cfg(feature = "layout-flex")]
            "flex-col-reverse" => self.updates.push((
                LayoutKey::FlexDirection,
                Layout::FlexDirection(FlexDirection::ColumnReverse),
            )),
            #[cfg(feature = "layout-flex")]
            "flex-wrap" => self
                .updates
                .push((LayoutKey::FlexWrap, Layout::FlexWrap(FlexWrap::Wrap))),
            #[cfg(feature = "layout-flex")]
            "flex-wrap-reverse" => self
                .updates
                .push((LayoutKey::FlexWrap, Layout::FlexWrap(FlexWrap::WrapReverse))),
            #[cfg(feature = "layout-flex")]
            "flex-nowrap" => self
                .updates
                .push((LayoutKey::FlexWrap, Layout::FlexWrap(FlexWrap::NoWrap))),
            #[cfg(feature = "layout-flex")]
            "flex-1" => {
                self.updates
                    .push((LayoutKey::FlexGrow, Layout::FlexGrow(1.0)));
                self.updates
                    .push((LayoutKey::FlexShrink, Layout::FlexShrink(1.0)));
                self.updates.push((
                    LayoutKey::FlexBasis,
                    Layout::FlexBasis(Dimension::Percent(0.0), Unit::default()),
                ));
            }
            #[cfg(feature = "layout-flex")]
            "flex-auto" => {
                self.updates
                    .push((LayoutKey::FlexGrow, Layout::FlexGrow(1.0)));
                self.updates
                    .push((LayoutKey::FlexShrink, Layout::FlexShrink(1.0)));
                self.updates.push((
                    LayoutKey::FlexBasis,
                    Layout::FlexBasis(Dimension::Auto, Unit::default()),
                ));
            }
            #[cfg(feature = "layout-flex")]
            "flex-initial" => {
                self.updates
                    .push((LayoutKey::FlexGrow, Layout::FlexGrow(0.0)));
                self.updates
                    .push((LayoutKey::FlexShrink, Layout::FlexShrink(1.0)));
                self.updates.push((
                    LayoutKey::FlexBasis,
                    Layout::FlexBasis(Dimension::Auto, Unit::default()),
                ));
            }
            #[cfg(feature = "layout-flex")]
            "flex-none" => {
                self.updates
                    .push((LayoutKey::FlexGrow, Layout::FlexGrow(0.0)));
                self.updates
                    .push((LayoutKey::FlexShrink, Layout::FlexShrink(0.0)));
                self.updates.push((
                    LayoutKey::FlexBasis,
                    Layout::FlexBasis(Dimension::Auto, Unit::default()),
                ));
            }
            #[cfg(any(feature = "layout-flex", feature = "layout-grid"))]
            "items-start" => self
                .updates
                .push((LayoutKey::AlignItems, Layout::AlignItems(AlignItems::Start))),
            #[cfg(any(feature = "layout-flex", feature = "layout-grid"))]
            "items-end" => self
                .updates
                .push((LayoutKey::AlignItems, Layout::AlignItems(AlignItems::End))),
            #[cfg(any(feature = "layout-flex", feature = "layout-grid"))]
            "items-center" => self.updates.push((
                LayoutKey::AlignItems,
                Layout::AlignItems(AlignItems::Center),
            )),
            #[cfg(any(feature = "layout-flex", feature = "layout-grid"))]
            "items-baseline" => self.updates.push((
                LayoutKey::AlignItems,
                Layout::AlignItems(AlignItems::Baseline),
            )),
            #[cfg(any(feature = "layout-flex", feature = "layout-grid"))]
            "items-stretch" => self.updates.push((
                LayoutKey::AlignItems,
                Layout::AlignItems(AlignItems::Stretch),
            )),
            #[cfg(any(feature = "layout-flex", feature = "layout-grid"))]
            "self-start" => self
                .updates
                .push((LayoutKey::AlignSelf, Layout::AlignSelf(AlignSelf::Start))),
            #[cfg(any(feature = "layout-flex", feature = "layout-grid"))]
            "self-end" => self
                .updates
                .push((LayoutKey::AlignSelf, Layout::AlignSelf(AlignSelf::End))),
            #[cfg(any(feature = "layout-flex", feature = "layout-grid"))]
            "self-center" => self
                .updates
                .push((LayoutKey::AlignSelf, Layout::AlignSelf(AlignSelf::Center))),
            #[cfg(any(feature = "layout-flex", feature = "layout-grid"))]
            "self-baseline" => self
                .updates
                .push((LayoutKey::AlignSelf, Layout::AlignSelf(AlignSelf::Baseline))),
            #[cfg(any(feature = "layout-flex", feature = "layout-grid"))]
            "self-stretch" => self
                .updates
                .push((LayoutKey::AlignSelf, Layout::AlignSelf(AlignSelf::Stretch))),
            _ => {
                // Remaining prefixes
                #[cfg(feature = "layout-flex")]
                {
                    if let Some(suffix) = class.strip_prefix("grow-") {
                        if let Some(v) = extract_bracket_value(suffix)
                            .and_then(|s| s.parse::<f32>().ok())
                            .or_else(|| suffix.parse::<f32>().ok())
                        {
                            self.updates
                                .push((LayoutKey::FlexGrow, Layout::FlexGrow(v)));
                        } else if class == "grow" {
                            self.updates
                                .push((LayoutKey::FlexGrow, Layout::FlexGrow(1.0)));
                        }
                    }
                    if class == "grow" {
                        self.updates
                            .push((LayoutKey::FlexGrow, Layout::FlexGrow(1.0)));
                    }
                    if let Some(suffix) = class.strip_prefix("shrink-") {
                        if let Some(v) = extract_bracket_value(suffix)
                            .and_then(|s| s.parse::<f32>().ok())
                            .or_else(|| suffix.parse::<f32>().ok())
                        {
                            self.updates
                                .push((LayoutKey::FlexShrink, Layout::FlexShrink(v)));
                        } else if class == "shrink" {
                            self.updates
                                .push((LayoutKey::FlexShrink, Layout::FlexShrink(1.0)));
                        }
                    }
                    if class == "shrink" {
                        self.updates
                            .push((LayoutKey::FlexShrink, Layout::FlexShrink(1.0)));
                    }
                    if let Some(suffix) = class.strip_prefix("basis-") {
                        if let Some((v, unit)) = cfg.resolve_dim_unit(suffix) {
                            self.updates
                                .push((LayoutKey::FlexBasis, Layout::FlexBasis(v, unit)));
                        }
                    }
                }
                #[cfg(feature = "layout-block")]
                if class.starts_with("text-") {
                    match class {
                        "text-left" => self.updates.push((
                            LayoutKey::TextAlign,
                            Layout::TextAlign(TextAlign::LegacyLeft),
                        )),
                        "text-center" => self.updates.push((
                            LayoutKey::TextAlign,
                            Layout::TextAlign(TextAlign::LegacyCenter),
                        )),
                        "text-right" => self.updates.push((
                            LayoutKey::TextAlign,
                            Layout::TextAlign(TextAlign::LegacyRight),
                        )),
                        _ => {}
                    }
                }
                if let Some(suffix) = class.strip_prefix("aspect-") {
                    if suffix == "square" {
                        self.updates
                            .push((LayoutKey::AspectRatio, Layout::AspectRatio(1.0)));
                    } else if suffix == "video" {
                        self.updates
                            .push((LayoutKey::AspectRatio, Layout::AspectRatio(16.0 / 9.0)));
                    } else if let Some(v) = extract_bracket_value(suffix) {
                        if let Some(n) = v.parse::<f32>().ok() {
                            self.updates
                                .push((LayoutKey::AspectRatio, Layout::AspectRatio(n)));
                        } else if v.contains('/') {
                            let p: Vec<&str> = v.split('/').collect();
                            if p.len() == 2 {
                                if let (Ok(n), Ok(d)) = (p[0].parse::<f32>(), p[1].parse::<f32>()) {
                                    if d != 0.0 {
                                        self.updates.push((
                                            LayoutKey::AspectRatio,
                                            Layout::AspectRatio(n / d),
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(suffix) = class.strip_prefix("scrollbar-") {
                    if let Some(v) = extract_bracket_value(suffix)
                        .and_then(|s| s.strip_suffix("px")?.parse::<f32>().ok())
                        .or_else(|| suffix.parse::<f32>().ok())
                    {
                        self.updates.push((
                            LayoutKey::ScrollbarWidth,
                            Layout::ScrollbarWidth(v, Unit::default()),
                        ));
                    }
                }
                #[cfg(any(feature = "layout-flex", feature = "layout-grid"))]
                {
                    match class {
                        "justify-start" => self.updates.push((
                            LayoutKey::JustifyContent,
                            Layout::JustifyContent(JustifyContent::Start),
                        )),
                        "justify-end" => self.updates.push((
                            LayoutKey::JustifyContent,
                            Layout::JustifyContent(JustifyContent::End),
                        )),
                        "justify-center" => self.updates.push((
                            LayoutKey::JustifyContent,
                            Layout::JustifyContent(JustifyContent::Center),
                        )),
                        "justify-between" => self.updates.push((
                            LayoutKey::JustifyContent,
                            Layout::JustifyContent(JustifyContent::SpaceBetween),
                        )),
                        "justify-around" => self.updates.push((
                            LayoutKey::JustifyContent,
                            Layout::JustifyContent(JustifyContent::SpaceAround),
                        )),
                        "justify-evenly" => self.updates.push((
                            LayoutKey::JustifyContent,
                            Layout::JustifyContent(JustifyContent::SpaceEvenly),
                        )),
                        "justify-stretch" => self.updates.push((
                            LayoutKey::JustifyContent,
                            Layout::JustifyContent(JustifyContent::Stretch),
                        )),
                        "content-start" => self.updates.push((
                            LayoutKey::AlignContent,
                            Layout::AlignContent(AlignContent::Start),
                        )),
                        "content-end" => self.updates.push((
                            LayoutKey::AlignContent,
                            Layout::AlignContent(AlignContent::End),
                        )),
                        "content-center" => self.updates.push((
                            LayoutKey::AlignContent,
                            Layout::AlignContent(AlignContent::Center),
                        )),
                        "content-between" => self.updates.push((
                            LayoutKey::AlignContent,
                            Layout::AlignContent(AlignContent::SpaceBetween),
                        )),
                        "content-around" => self.updates.push((
                            LayoutKey::AlignContent,
                            Layout::AlignContent(AlignContent::SpaceAround),
                        )),
                        "content-evenly" => self.updates.push((
                            LayoutKey::AlignContent,
                            Layout::AlignContent(AlignContent::SpaceEvenly),
                        )),
                        "content-stretch" => self.updates.push((
                            LayoutKey::AlignContent,
                            Layout::AlignContent(AlignContent::Stretch),
                        )),
                        _ => {}
                    }
                }
            }
        }
    }

    pub(crate) fn apply(self, selector: &mut LayoutResolver, state: ControlState) {
        for (key, layout) in self.updates {
            selector.update(state, key, layout);
        }

        if self.pl.is_some() || self.pr.is_some() || self.pt.is_some() || self.pb.is_some() {
            let (pl, pl_unit) = self
                .pl
                .unwrap_or((LengthPercentage::Length(0.0), Unit::default()));
            let (pr, pr_unit) = self
                .pr
                .unwrap_or((LengthPercentage::Length(0.0), Unit::default()));
            let (pt, pt_unit) = self
                .pt
                .unwrap_or((LengthPercentage::Length(0.0), Unit::default()));
            let (pb, pb_unit) = self
                .pb
                .unwrap_or((LengthPercentage::Length(0.0), Unit::default()));
            selector.update(
                state,
                LayoutKey::Padding,
                Layout::Padding(
                    Rect {
                        left: pl,
                        right: pr,
                        top: pt,
                        bottom: pb,
                    },
                    Rect {
                        left: pl_unit,
                        right: pr_unit,
                        top: pt_unit,
                        bottom: pb_unit,
                    },
                ),
            );
        }

        if self.ml.is_some() || self.mr.is_some() || self.mt.is_some() || self.mb.is_some() {
            let (ml, ml_unit) = self
                .ml
                .unwrap_or((LengthPercentageAuto::Length(0.0), Unit::default()));
            let (mr, mr_unit) = self
                .mr
                .unwrap_or((LengthPercentageAuto::Length(0.0), Unit::default()));
            let (mt, mt_unit) = self
                .mt
                .unwrap_or((LengthPercentageAuto::Length(0.0), Unit::default()));
            let (mb, mb_unit) = self
                .mb
                .unwrap_or((LengthPercentageAuto::Length(0.0), Unit::default()));
            selector.update(
                state,
                LayoutKey::Margin,
                Layout::Margin(
                    Rect {
                        left: ml,
                        right: mr,
                        top: mt,
                        bottom: mb,
                    },
                    Rect {
                        left: ml_unit,
                        right: mr_unit,
                        top: mt_unit,
                        bottom: mb_unit,
                    },
                ),
            );
        }

        if self.il.is_some() || self.ir.is_some() || self.it.is_some() || self.ib.is_some() {
            let (il, il_unit) = self
                .il
                .unwrap_or((LengthPercentageAuto::Auto, Unit::default()));
            let (ir, ir_unit) = self
                .ir
                .unwrap_or((LengthPercentageAuto::Auto, Unit::default()));
            let (it, it_unit) = self
                .it
                .unwrap_or((LengthPercentageAuto::Auto, Unit::default()));
            let (ib, ib_unit) = self
                .ib
                .unwrap_or((LengthPercentageAuto::Auto, Unit::default()));
            selector.update(
                state,
                LayoutKey::Inset,
                Layout::Inset(
                    Rect {
                        left: il,
                        right: ir,
                        top: it,
                        bottom: ib,
                    },
                    Rect {
                        left: il_unit,
                        right: ir_unit,
                        top: it_unit,
                        bottom: ib_unit,
                    },
                ),
            );
        }

        if self.bd_l.is_some() || self.bd_r.is_some() || self.bd_t.is_some() || self.bd_b.is_some()
        {
            let (bd_l, bd_l_unit) = self
                .bd_l
                .unwrap_or((LengthPercentage::Length(0.0), Unit::default()));
            let (bd_r, bd_r_unit) = self
                .bd_r
                .unwrap_or((LengthPercentage::Length(0.0), Unit::default()));
            let (bd_t, bd_t_unit) = self
                .bd_t
                .unwrap_or((LengthPercentage::Length(0.0), Unit::default()));
            let (bd_b, bd_b_unit) = self
                .bd_b
                .unwrap_or((LengthPercentage::Length(0.0), Unit::default()));
            selector.update(
                state,
                LayoutKey::Border,
                Layout::Border(
                    Rect {
                        left: bd_l,
                        right: bd_r,
                        top: bd_t,
                        bottom: bd_b,
                    },
                    Rect {
                        left: bd_l_unit,
                        right: bd_r_unit,
                        top: bd_t_unit,
                        bottom: bd_b_unit,
                    },
                ),
            );
        }

        if self.w.is_some() || self.h.is_some() {
            let (width, width_unit) = self.w.unwrap_or((Dimension::Auto, Unit::default()));
            let (height, height_unit) = self.h.unwrap_or((Dimension::Auto, Unit::default()));
            selector.update(
                state,
                LayoutKey::Size,
                Layout::Size(
                    Size { width, height },
                    Size {
                        width: width_unit,
                        height: height_unit,
                    },
                ),
            );
        }
        if self.min_w.is_some() || self.min_h.is_some() {
            let (width, width_unit) = self.min_w.unwrap_or((Dimension::Auto, Unit::default()));
            let (height, height_unit) = self.min_h.unwrap_or((Dimension::Auto, Unit::default()));
            selector.update(
                state,
                LayoutKey::MinSize,
                Layout::MinSize(
                    Size { width, height },
                    Size {
                        width: width_unit,
                        height: height_unit,
                    },
                ),
            );
        }
        if self.max_w.is_some() || self.max_h.is_some() {
            let (width, width_unit) = self.max_w.unwrap_or((Dimension::Auto, Unit::default()));
            let (height, height_unit) = self.max_h.unwrap_or((Dimension::Auto, Unit::default()));
            selector.update(
                state,
                LayoutKey::MaxSize,
                Layout::MaxSize(
                    Size { width, height },
                    Size {
                        width: width_unit,
                        height: height_unit,
                    },
                ),
            );
        }

        #[cfg(any(feature = "layout-flex", feature = "layout-grid"))]
        if self.gap_w.is_some() || self.gap_h.is_some() {
            let (width, width_unit) = self
                .gap_w
                .unwrap_or((LengthPercentage::Length(0.0), Unit::default()));
            let (height, height_unit) = self
                .gap_h
                .unwrap_or((LengthPercentage::Length(0.0), Unit::default()));
            selector.update(
                state,
                LayoutKey::Gap,
                Layout::Gap(
                    Size { width, height },
                    Size {
                        width: width_unit,
                        height: height_unit,
                    },
                ),
            );
        }

        if self.of_x.is_some() || self.of_y.is_some() {
            selector.update(
                state,
                LayoutKey::Overflow,
                Layout::Overflow(Point {
                    x: self.of_x.unwrap_or(Overflow::Visible),
                    y: self.of_y.unwrap_or(Overflow::Visible),
                }),
            );
        }

        #[cfg(feature = "layout-grid")]
        {
            if self.row_start.is_some() || self.row_end.is_some() {
                selector.update(
                    state,
                    LayoutKey::GridRow,
                    Layout::GridRow(Line {
                        start: self.row_start.unwrap_or(GridPlacement::Auto),
                        end: self.row_end.unwrap_or(GridPlacement::Auto),
                    }),
                );
            }
            if self.col_start.is_some() || self.col_end.is_some() {
                selector.update(
                    state,
                    LayoutKey::GridColumn,
                    Layout::GridColumn(Line {
                        start: self.col_start.unwrap_or(GridPlacement::Auto),
                        end: self.col_end.unwrap_or(GridPlacement::Auto),
                    }),
                );
            }
        }
    }
}

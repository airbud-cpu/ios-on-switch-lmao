// SPDX-License-Identifier: GPL-3.0-or-later
use gpui::{AnyElement, App, Div, FontWeight, Hsla, ParentElement, SharedString, Styled, div, px, rgb, svg};
use gpui_kit::component::theme::{Theme, ThemeMode};

use crate::assets::SWITCH_MARK_PATH;

pub const KAPTON_HEX: u32 = 0xF0A21E;
pub const KAPTON_HOVER_HEX: u32 = 0xE29616;
pub const KAPTON_ACTIVE_HEX: u32 = 0xCE8610;
pub const AMBER_INK_HEX: u32 = 0x9A5B00;
pub const INK_DARK_HEX: u32 = 0x16181B;

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub paper: Hsla,
    pub paper_2: Hsla,
    pub ink: Hsla,
    pub body: Hsla,
    pub ink_2: Hsla,
    pub rule: Hsla,
    pub kapton: Hsla,
    pub kapton_hover: Hsla,
    pub kapton_ink: Hsla,
    pub amber_accent_text: Hsla,
    pub segment_fat_used: Hsla,
    pub segment_fat_relocate: Hsla,
    pub segment_fat_free: Hsla,
    pub segment_other: Hsla,
    pub danger_ink: Hsla,
}

impl Palette {
    pub fn light() -> Self {
        Self {
            dark: false,
            paper: rgb(0xFFFFFF).into(),
            paper_2: rgb(0xF5F5F2).into(),
            ink: rgb(INK_DARK_HEX).into(),
            body: rgb(0x33373D).into(),
            ink_2: rgb(0x4A4F57).into(),
            rule: rgb(0xDCDDD9).into(),
            kapton: rgb(KAPTON_HEX).into(),
            kapton_hover: rgb(KAPTON_HOVER_HEX).into(),
            kapton_ink: rgb(INK_DARK_HEX).into(),
            amber_accent_text: rgb(AMBER_INK_HEX).into(),
            segment_fat_used: rgb(0x33373D).into(),
            segment_fat_relocate: rgb(0x6C717A).into(),
            segment_fat_free: rgb(0xE8E9E4).into(),
            segment_other: rgb(0xA4A8B0).into(),
            danger_ink: rgb(0xA4261E).into(),
        }
    }

    pub fn dark() -> Self {
        Self {
            dark: true,
            paper: rgb(0x121315).into(),
            paper_2: rgb(0x1A1C1F).into(),
            ink: rgb(0xECEDEA).into(),
            body: rgb(0xC9CCD1).into(),
            ink_2: rgb(0xA3A8AF).into(),
            rule: rgb(0x2B2D31).into(),
            kapton: rgb(KAPTON_HEX).into(),
            kapton_hover: rgb(0xF4B13E).into(),
            kapton_ink: rgb(INK_DARK_HEX).into(),
            amber_accent_text: rgb(KAPTON_HEX).into(),
            segment_fat_used: rgb(0xD2D5DA).into(),
            segment_fat_relocate: rgb(0x888E97).into(),
            segment_fat_free: rgb(0x23262A).into(),
            segment_other: rgb(0x525760).into(),
            danger_ink: rgb(0xF06A60).into(),
        }
    }

    pub fn for_mode(dark: bool) -> Self {
        if dark { Self::dark() } else { Self::light() }
    }
}

pub fn apply_service_manual_theme(dark: bool, cx: &mut App) {
    let mode = if dark { ThemeMode::Dark } else { ThemeMode::Light };
    Theme::change(mode, None, cx);
    let p = Palette::for_mode(dark);

    Theme::update(cx, |theme| {
        theme.radius = px(2.0);
        theme.radius_lg = px(2.0);
        theme.shadow = false;
        theme.font_size = px(14.0);
        theme.mono_font_size = px(12.5);

        let c = &mut theme.colors;
        c.background = p.paper;
        c.foreground = p.ink;
        c.border = p.rule;
        c.input = p.ink_2;
        c.ring = p.kapton;
        c.caret = p.ink;
        c.selection = p.kapton.alpha(0.32);

        c.muted = p.paper_2;
        c.muted_foreground = p.ink_2;
        c.secondary = p.paper_2;
        c.secondary_hover = p.rule;
        c.secondary_active = p.rule;
        c.secondary_foreground = p.ink;

        c.primary = p.kapton;
        c.primary_hover = p.kapton_hover;
        c.primary_active = rgb(KAPTON_ACTIVE_HEX).into();
        c.primary_foreground = p.kapton_ink;

        c.button_primary = p.kapton;
        c.button_primary_hover = p.kapton_hover;
        c.button_primary_active = rgb(KAPTON_ACTIVE_HEX).into();
        c.button_primary_foreground = p.kapton_ink;

        c.button = p.paper;
        c.button_hover = p.paper_2;
        c.button_active = p.rule;
        c.button_foreground = p.ink;

        c.accent = p.paper_2;
        c.accent_foreground = p.ink;

        c.slider_bar = p.kapton;
        c.slider_thumb = p.ink;
        c.progress_bar = p.kapton;

        c.title_bar = p.paper;
        c.title_bar_border = p.rule;
        c.sidebar = p.paper_2;
        c.sidebar_border = p.rule;
        c.sidebar_foreground = p.ink;
        c.scrollbar = p.paper;
        c.scrollbar_thumb = p.rule;
        c.scrollbar_thumb_hover = p.ink_2;
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SquareMark {
    Filled,
    Open,
    Active,
    Failed,
}

/// Drawn square status mark per DESIGN.md ("The Mark-Not-Hue Rule").
pub fn status_square(mark: SquareMark, p: &Palette) -> Div {
    match mark {
        SquareMark::Filled => div().w(px(8.0)).h(px(8.0)).flex_shrink_0().bg(p.ink),
        SquareMark::Open => div()
            .w(px(8.0))
            .h(px(8.0))
            .flex_shrink_0()
            .border(px(1.5))
            .border_color(p.ink_2),
        SquareMark::Active => div()
            .w(px(8.0))
            .h(px(8.0))
            .flex_shrink_0()
            .bg(p.kapton)
            .border_1()
            .border_color(p.ink),
        SquareMark::Failed => div().w(px(8.0)).h(px(8.0)).flex_shrink_0().bg(p.danger_ink),
    }
}

pub fn brand_mark(size_px: f32) -> Div {
    let radius = size_px * 0.224;
    let icon_size = size_px * 0.86;
    div()
        .w(px(size_px))
        .h(px(size_px))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(KAPTON_HEX))
        .rounded(px(radius))
        .child(
            svg()
                .path(SWITCH_MARK_PATH)
                .w(px(icon_size))
                .h(px(icon_size))
                .text_color(rgb(INK_DARK_HEX)),
        )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BalloonState {
    Done,
    Current,
    Upcoming,
}

pub fn step_balloon(number: usize, state: BalloonState, p: &Palette) -> Div {
    let base = div()
        .w(px(28.0))
        .h(px(28.0))
        .flex_shrink_0()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD);

    match state {
        BalloonState::Current => base.bg(p.kapton).text_color(p.kapton_ink).child(format!("{number}")),
        BalloonState::Done => base.bg(p.ink).text_color(p.paper).child(format!("{number}")),
        BalloonState::Upcoming => base
            .bg(p.paper)
            .border_1()
            .border_color(p.rule)
            .text_color(p.ink_2)
            .child(format!("{number}")),
    }
}

pub fn section_header(title: impl Into<SharedString>, right_note: Option<SharedString>, p: &Palette) -> Div {
    let mut row = div()
        .w_full()
        .pb(px(6.0))
        .border_b_1()
        .border_color(p.ink)
        .flex()
        .items_baseline()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink)
                .child(title.into()),
        );
    if let Some(note) = right_note {
        row = row.child(div().text_xs().text_color(p.ink_2).child(note));
    }
    row
}

/// Framed warning plate per DESIGN.md: 1px ink frame on paper with a 5px Kapton amber top band.
pub fn warning_plate(title: impl Into<SharedString>, body: AnyElement, p: &Palette) -> Div {
    div()
        .w_full()
        .bg(p.paper)
        .border_1()
        .border_color(p.ink)
        .rounded(px(2.0))
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(div().w_full().h(px(5.0)).bg(p.kapton))
        .child(
            div()
                .px(px(16.0))
                .py(px(12.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .child(title.into()),
                )
                .child(body),
        )
}

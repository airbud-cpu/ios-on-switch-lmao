// SPDX-License-Identifier: GPL-3.0-or-later
use gpui::{AnyElement, App, Div, FontWeight, Hsla, ParentElement, SharedString, Styled, div, px, rgb};
use gpui_kit::component::theme::{Theme, ThemeMode};

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub paper: Hsla,
    pub paper_2: Hsla,
    pub ink: Hsla,
    pub body: Hsla,
    pub ink_2: Hsla,
    pub rule: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub on_accent: Hsla,
    pub accent_pressed: Hsla,
    pub selected: Hsla,
    pub sidebar: Hsla,
    pub segment_fat_used: Hsla,
    pub segment_fat_relocate: Hsla,
    pub segment_fat_free: Hsla,
    pub segment_other: Hsla,
    pub danger_ink: Hsla,
}

impl Palette {
    pub fn light() -> Self {
        Self {
            paper: rgb(0xFBF7FC).into(),
            paper_2: rgb(0xFFFFFF).into(),
            ink: rgb(0x302434).into(),
            body: rgb(0x47384C).into(),
            ink_2: rgb(0x665A6D).into(),
            rule: rgb(0xDCD1DF).into(),
            accent: rgb(0x78486E).into(),
            accent_hover: rgb(0x693A60).into(),
            on_accent: rgb(0xFFFFFF).into(),
            accent_pressed: rgb(0x5A3054).into(),
            selected: rgb(0xF0DFEB).into(),
            sidebar: rgb(0xF1E8F4).into(),
            segment_fat_used: rgb(0x8B759C).into(),
            segment_fat_relocate: rgb(0xAD7F9D).into(),
            segment_fat_free: rgb(0xEFEBF1).into(),
            segment_other: rgb(0xBFB5CB).into(),
            danger_ink: rgb(0x9A3544).into(),
        }
    }

    pub fn dark() -> Self {
        Self {
            paper: rgb(0x211D2B).into(),
            paper_2: rgb(0x2D2637).into(),
            ink: rgb(0xFCF5FF).into(),
            body: rgb(0xE6DBEC).into(),
            ink_2: rgb(0xC6B8D1).into(),
            rule: rgb(0x51445D).into(),
            accent: rgb(0xE9BDDF).into(),
            accent_hover: rgb(0xF5CFEA).into(),
            on_accent: rgb(0x312139).into(),
            accent_pressed: rgb(0xD9AACF).into(),
            selected: rgb(0x45374F).into(),
            sidebar: rgb(0x382D44).into(),
            segment_fat_used: rgb(0xAE9BC1).into(),
            segment_fat_relocate: rgb(0xC796AD).into(),
            segment_fat_free: rgb(0x55475F).into(),
            segment_other: rgb(0x82728F).into(),
            danger_ink: rgb(0xFFACB9).into(),
        }
    }

    pub fn for_mode(dark: bool) -> Self {
        if dark { Self::dark() } else { Self::light() }
    }
}

pub fn apply_installer_theme(dark: bool, cx: &mut App) {
    let mode = if dark { ThemeMode::Dark } else { ThemeMode::Light };
    Theme::change(mode, None, cx);
    let p = Palette::for_mode(dark);

    Theme::update(cx, |theme| {
        theme.radius = px(8.0);
        theme.radius_lg = px(12.0);
        theme.shadow = false;
        theme.font_size = px(14.0);
        theme.mono_font_size = px(12.5);

        let c = &mut theme.colors;
        c.background = p.paper;
        c.foreground = p.ink;
        c.border = p.rule;
        c.input = p.ink_2;
        c.ring = p.accent;
        c.caret = p.ink;
        c.selection = p.accent.alpha(0.32);

        c.muted = p.paper_2;
        c.muted_foreground = p.ink_2;
        c.secondary = p.paper_2;
        c.secondary_hover = p.rule;
        c.secondary_active = p.rule;
        c.secondary_foreground = p.ink;

        c.primary = p.accent;
        c.primary_hover = p.accent_hover;
        c.primary_active = p.accent_pressed;
        c.primary_foreground = p.on_accent;

        c.button_primary = p.accent;
        c.button_primary_hover = p.accent_hover;
        c.button_primary_active = p.accent_pressed;
        c.button_primary_foreground = p.on_accent;

        c.button = p.paper;
        c.button_hover = p.paper_2;
        c.button_active = p.rule;
        c.button_foreground = p.ink;

        c.accent = p.selected;
        c.accent_foreground = p.ink;

        c.slider_bar = p.accent;
        c.slider_thumb = p.ink;
        c.progress_bar = p.accent;

        c.title_bar = p.paper_2;
        c.title_bar_border = p.rule;
        c.sidebar = p.sidebar;
        c.sidebar_border = p.rule;
        c.sidebar_foreground = p.ink;
        c.scrollbar = p.paper;
        c.scrollbar_thumb = p.rule;
        c.scrollbar_thumb_hover = p.ink_2;
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusMark {
    Filled,
    Open,
    Active,
    Failed,
}

pub fn status_mark(mark: StatusMark, p: &Palette) -> Div {
    let dot = div().size(px(10.0)).flex_shrink_0().rounded_full();
    match mark {
        StatusMark::Filled => dot.bg(p.ink_2),
        StatusMark::Open => dot.border_1().border_color(p.ink_2),
        StatusMark::Active => dot.border(px(3.0)).border_color(p.accent).bg(p.paper),
        StatusMark::Failed => dot.bg(p.danger_ink),
    }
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
        BalloonState::Current => base.bg(p.accent).text_color(p.on_accent).child(format!("{number}")),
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
        .border_color(p.rule)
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

pub fn warning_plate(title: impl Into<SharedString>, body: AnyElement, p: &Palette) -> Div {
    div()
        .w_full()
        .p(px(16.0))
        .bg(p.paper_2)
        .border_1()
        .border_color(p.rule)
        .rounded(px(12.0))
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
        .child(body)
}

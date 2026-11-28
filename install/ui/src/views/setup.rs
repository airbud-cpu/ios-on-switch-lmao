// SPDX-License-Identifier: GPL-3.0-or-later
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, px,
};
use gpui_kit::component::ActiveTheme;

use crate::mock::{Mode, WizardState};
use crate::theme::{Palette, StatusMark, section_header, status_mark};

use super::InstallerApp;

pub fn render_setup(state: &WizardState, p: &Palette, cx: &mut Context<InstallerApp>) -> impl IntoElement {
    let mono = cx.theme().mono_font_family.clone();
    let modes = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .children(Mode::ALL.iter().enumerate().map(|(idx, &mode)| {
            let selected = state.mode == mode;
            let mark = if selected { StatusMark::Active } else { StatusMark::Open };
            div()
                .id(("mode-card", idx))
                .w_full()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(12.0))
                .px(px(14.0))
                .py(px(9.0))
                .rounded(px(9.0))
                .bg(if selected { p.selected } else { p.paper_2 })
                .border_1()
                .border_color(if selected { p.accent } else { p.rule })
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .on_click(cx.listener(move |this, _, window, cx| this.select_mode(mode, window, cx)))
                .child(status_mark(mark, p))
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child(mode.label()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .whitespace_normal()
                                .text_color(p.ink_2)
                                .child(mode.summary()),
                        ),
                )
        }));

    let mut content = div().w_full().flex().flex_col().gap(px(22.0)).child(
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(section_header("Operation", None, p))
            .child(modes),
    );

    if state.mode.needs_build() {
        let rows = div()
            .w_full()
            .flex()
            .flex_col()
            .children(state.builds.iter().enumerate().map(|(idx, build)| {
                let supported = build.is_supported();
                let selected = state.selected_build_id == build.id && supported;
                let build_id = build.id.clone();

                let mark = if !supported {
                    StatusMark::Open
                } else if selected {
                    StatusMark::Active
                } else {
                    StatusMark::Filled
                };

                let mut row = div()
                    .id(("build-row", idx))
                    .w_full()
                    .px(px(12.0))
                    .py(px(11.0))
                    .border_b_1()
                    .border_color(p.rule)
                    .bg(if selected { p.selected } else { p.paper_2 })
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0));

                if supported {
                    row =
                        row.cursor_pointer()
                            .hover(|s| s.bg(p.paper_2))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state.selected_build_id = build_id.clone();
                                cx.notify();
                            }));
                } else {
                    row = row.opacity(0.84);
                }

                let left = div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(status_mark(mark, p))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(if supported { p.ink } else { p.ink_2 })
                                            .child(build.label.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_family(mono.clone())
                                            .text_color(p.ink_2)
                                            .child(format!("{} · {}", build.id, build.product)),
                                    ),
                            )
                            .child(
                                div().text_xs().text_color(p.ink_2).child(
                                    build
                                        .unsupported_reason
                                        .clone()
                                        .unwrap_or_else(|| build.download_summary.clone()),
                                ),
                            ),
                    );

                let right_badge = if selected {
                    div()
                        .px(px(7.0))
                        .py(px(2.0))
                        .rounded(px(9.0))
                        .bg(p.accent)
                        .text_color(p.on_accent)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Selected")
                } else if !supported {
                    div()
                        .px(px(7.0))
                        .py(px(2.0))
                        .rounded(px(9.0))
                        .border_1()
                        .border_color(p.rule)
                        .text_color(p.ink_2)
                        .text_xs()
                        .child("Incompatible")
                } else {
                    div()
                        .text_xs()
                        .font_family(mono.clone())
                        .text_color(p.ink_2)
                        .child(build.release_tag.clone())
                };

                row.child(left).child(right_badge)
            }));

        content = content.child(
            div()
                .flex()
                .flex_col()
                .child(section_header("iPadOS release", Some("Switch OLED releases".into()), p))
                .child(rows),
        );
    } else {
        content = content.child(
            div()
                .w_full()
                .p(px(14.0))
                .bg(p.paper_2)
                .border_1()
                .border_color(p.rule)
                .rounded(px(9.0))
                .text_xs()
                .text_color(p.body)
                .child(
                    "Partition-only mode creates a 16 MiB-aligned iOS-setup partition without downloading an IPSW. \
                     Run Install iPadOS afterwards to populate it.",
                ),
        );
    }

    content
}

// SPDX-License-Identifier: GPL-3.0-or-later
use gpui::{Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, px};
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::input::{Input, InputState};

use crate::mock::{WizardState, format_bytes, format_gib};
use crate::theme::{Palette, StatusMark, section_header, status_mark, warning_plate};

use super::InstallerApp;

pub fn render_confirm(
    state: &WizardState,
    confirm_input: &Entity<InputState>,
    p: &Palette,
    cx: &mut Context<InstallerApp>,
) -> impl IntoElement {
    let mono = cx.theme().mono_font_family.clone();
    let Some(card) = state.selected_card() else {
        return div().child("No card selected.");
    };

    let build_text = if state.mode.needs_build() {
        state
            .selected_build()
            .map(|b| format!("{} ({} · {})", b.label, b.id, b.product))
            .unwrap_or_else(|| "None".to_owned())
    } else {
        "None (partition only)".to_owned()
    };

    let size_text = if state.resume_journal {
        "Resume existing 64 GiB journal".to_owned()
    } else if state.mode.needs_size() {
        format_gib(state.ios_size_bytes)
    } else {
        card.slot.label()
    };

    let summary_rows = div()
        .w_full()
        .flex()
        .flex_col()
        .child(spec_row("Operation", state.mode.label(), &mono, p))
        .child(spec_row("iPadOS Build", &build_text, &mono, p))
        .child(spec_row(
            "Target microSD",
            &format!(
                "{} (/dev/{} · {})",
                card.name,
                card.id,
                format_bytes(card.capacity_bytes)
            ),
            &mono,
            p,
        ))
        .child(spec_row("Partition Allocation", &size_text, &mono, p));

    let columns = div()
        .w_full()
        .flex()
        .gap(px(12.0))
        .child(checklist_plate(
            "Preserved",
            StatusMark::Filled,
            &state.preserved_items(),
            p,
        ))
        .child(checklist_plate(
            "Modified or overwritten",
            StatusMark::Active,
            &state.overwritten_items(),
            p,
        ));

    let matched = card.matches_confirm(&state.confirm_text);
    let warn_body =
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(div().text_xs().text_color(p.body).line_height(px(18.0)).child(
                "In the real installer, starting writes directly to raw sectors on the selected microSD card. \
                     Here, the action runs a harmless in-memory simulation with zero disk I/O.",
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(div().text_xs().text_color(p.ink).child("Type"))
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(2.0))
                            .bg(p.paper_2)
                            .border_1()
                            .border_color(p.rule)
                            .rounded(px(9.0))
                            .font_family(mono.clone())
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.ink)
                            .child(card.id.clone()),
                    )
                    .child(div().text_xs().text_color(p.ink).child("to unlock the start button:")),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(div().w(px(240.0)).child(Input::new(confirm_input).cleanable(true)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(status_mark(
                                if matched { StatusMark::Filled } else { StatusMark::Open },
                                p,
                            ))
                            .child(div().text_xs().text_color(if matched { p.ink } else { p.ink_2 }).child(
                                if matched {
                                    "Device confirmed"
                                } else {
                                    "Waiting for exact match"
                                },
                            )),
                    ),
            )
            .into_any_element();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(18.0))
        .child(
            div()
                .flex()
                .flex_col()
                .child(section_header(
                    "Installation plan",
                    Some("Verify before start".into()),
                    p,
                ))
                .child(summary_rows),
        )
        .child(columns)
        .child(warning_plate("Confirm Target Device", warn_body, p))
}

fn spec_row(key: &str, val: &str, mono: &SharedString, p: &Palette) -> impl IntoElement {
    div()
        .w_full()
        .py(px(8.0))
        .border_b_1()
        .border_color(p.rule)
        .flex()
        .items_baseline()
        .justify_between()
        .gap(px(16.0))
        .child(div().text_xs().text_color(p.ink_2).child(key.to_owned()))
        .child(
            div()
                .text_xs()
                .font_family(mono.clone())
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.ink)
                .child(val.to_owned()),
        )
}

fn checklist_plate(title: &str, mark: StatusMark, items: &[String], p: &Palette) -> impl IntoElement {
    div()
        .flex_1()
        .p(px(14.0))
        .bg(p.paper_2)
        .border_1()
        .border_color(p.rule)
        .rounded(px(9.0))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink)
                .child(title.to_owned()),
        )
        .children(items.iter().map(|item| {
            div()
                .flex()
                .items_start()
                .gap(px(8.0))
                .child(div().pt(px(4.0)).child(status_mark(mark, p)))
                .child(
                    div()
                        .text_xs()
                        .text_color(p.body)
                        .line_height(px(17.0))
                        .child(item.clone()),
                )
        }))
}

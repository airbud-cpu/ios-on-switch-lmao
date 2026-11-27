// SPDX-License-Identifier: GPL-3.0-or-later
use gpui::{
    Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, px, relative,
};
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::button::{Button, ButtonVariants};

use crate::mock::{CardOption, WizardState, format_bytes};
use crate::theme::{Palette, SquareMark, status_square, warning_plate};

use super::InstallerApp;

pub fn render_card_picker(state: &WizardState, p: &Palette, cx: &mut Context<InstallerApp>) -> impl IntoElement {
    let mono = cx.theme().mono_font_family.clone();
    let mut root = div().w_full().flex().flex_col().gap(px(16.0));

    if let Some((card_id, journal)) = state
        .cards
        .iter()
        .find_map(|c| c.pending_journal.as_ref().map(|j| (c.id.clone(), j.clone())))
    {
        let body = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.body)
                            .child(format!("{} ({}% complete)", journal.stage, journal.progress_pct)),
                    )
                    .child(div().text_xs().text_color(p.ink_2).child(journal.detail)),
            )
            .child(
                Button::new("resume-journal-btn")
                    .primary()
                    .label("Resume Journal")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.choose_resume_journal(&card_id, window, cx);
                    })),
            )
            .into_any_element();

        root = root.child(warning_plate(
            "Interrupted partitioning journal detected on /dev/disk4",
            body,
            p,
        ));
    }

    let header = div()
        .w_full()
        .pb(px(6.0))
        .border_b_1()
        .border_color(p.ink)
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink)
                .child("DETECTED REMOVABLE MEDIA"),
        )
        .child(
            Button::new("rescan-cards-btn")
                .outline()
                .compact()
                .label("Rescan")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.rescan_cards(cx);
                })),
        );

    if state.cards.is_empty() {
        let empty = div()
            .w_full()
            .py(px(32.0))
            .px(px(20.0))
            .bg(p.paper_2)
            .border_1()
            .border_color(p.rule)
            .rounded(px(2.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(status_square(SquareMark::Open, p))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.ink)
                            .child("No Nintendo Switch microSD card detected"),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(p.ink_2)
                    .child("Insert a microSD card formatted by hekate, or load demo cards to preview the flow."),
            )
            .child(
                div().pt(px(6.0)).child(
                    Button::new("insert-demo-cards-btn")
                        .primary()
                        .label("Insert Demo Cards")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.insert_demo_cards(window, cx);
                        })),
                ),
            );
        return root.child(div().flex().flex_col().gap(px(12.0)).child(header).child(empty));
    }

    let list = div().w_full().flex().flex_col().gap(px(8.0)).children(
        state
            .cards
            .iter()
            .enumerate()
            .map(|(idx, card)| render_card_row(idx, card, state, &mono, p, cx)),
    );

    root.child(div().flex().flex_col().gap(px(10.0)).child(header).child(list))
}

fn render_card_row(
    idx: usize,
    card: &CardOption,
    state: &WizardState,
    mono: &SharedString,
    p: &Palette,
    cx: &mut Context<InstallerApp>,
) -> Stateful<Div> {
    let usability = card.usable_for_mode(state.mode);
    let usable = usability.is_ok();
    let selected = state.selected_card_id.as_deref() == Some(card.id.as_str()) && usable;
    let card_id = card.id.clone();

    let mark = if !usable {
        SquareMark::Open
    } else if selected {
        SquareMark::Active
    } else {
        SquareMark::Filled
    };

    let mut plate = div()
        .id(("sd-card-row", idx))
        .w_full()
        .p(px(14.0))
        .bg(if selected { p.paper_2 } else { p.paper })
        .border_1()
        .border_color(if selected { p.ink } else { p.rule })
        .rounded(px(2.0))
        .flex()
        .flex_col()
        .gap(px(8.0));

    if usable {
        plate = plate
            .cursor_pointer()
            .hover(|s| s.bg(p.paper_2))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.select_card(&card_id, window, cx);
            }));
    } else {
        plate = plate.opacity(0.62);
    }

    let top = div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(status_square(mark, p))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if usable { p.ink } else { p.ink_2 })
                        .child(card.name.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(mono.clone())
                        .text_color(p.ink_2)
                        .child(format!("/dev/{}", card.id)),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .px(px(6.0))
                        .py(px(2.0))
                        .border_1()
                        .border_color(p.rule)
                        .rounded(px(2.0))
                        .text_xs()
                        .font_family(mono.clone())
                        .text_color(p.ink_2)
                        .child(card.slot.label()),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(mono.clone())
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .child(format_bytes(card.capacity_bytes)),
                ),
        );

    let sub = div()
        .pl(px(18.0))
        .text_xs()
        .text_color(p.body)
        .child(format!("{} · {}", card.scheme, card.layout_summary));

    let mut out = plate.child(top).child(sub);

    if let Some(constraints) = &card.size_constraints {
        let total = constraints.total_card_bytes.max(1) as f32;
        let used_w = (constraints.fat_used_bytes as f32 / total).clamp(0.02, 1.0);
        let free_bytes = constraints.fat_total_bytes.saturating_sub(constraints.fat_used_bytes);
        let free_w = (free_bytes as f32 / total).clamp(0.0, 1.0);
        let other_w = (constraints.other_partitions_bytes as f32 / total).clamp(0.0, 1.0);

        out = out.child(
            div().pl(px(18.0)).w_full().child(
                div()
                    .w_full()
                    .h(px(6.0))
                    .border_1()
                    .border_color(p.rule)
                    .flex()
                    .overflow_hidden()
                    .child(div().h_full().w(relative(used_w)).bg(p.segment_fat_used))
                    .child(div().h_full().w(relative(free_w)).bg(p.segment_fat_free))
                    .child(div().h_full().w(relative(other_w)).bg(p.segment_other)),
            ),
        );
    }

    if let Err(reason) = usability {
        out = out.child(div().pl(px(18.0)).text_xs().text_color(p.ink_2).child(reason));
    }

    out
}

// SPDX-License-Identifier: GPL-3.0-or-later
use gpui::{Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, px, relative};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::slider::{Slider, SliderState};
use gpui_kit::component::{ActiveTheme, Disableable};

use crate::mock::{COARSE_STEP_BYTES, FINE_STEP_BYTES, GIB, WizardState, format_bytes, format_gib};
use crate::theme::{Palette, section_header};

use super::InstallerApp;

const PRESET_GIBS: [u64; 4] = [32, 64, 128, 256];

pub fn render_size_config(
    state: &WizardState,
    slider: &Entity<SliderState>,
    p: &Palette,
    cx: &mut Context<InstallerApp>,
) -> impl IntoElement {
    let mono = cx.theme().mono_font_family.clone();
    let Some(card) = state.selected_card() else {
        return div().child("Select a card first.");
    };
    let Some(constraints) = card.size_constraints.as_ref() else {
        return div().child("Selected card cannot be partitioned.");
    };

    let seg = constraints.segments(state.ios_size_bytes);
    let total = seg.total_bytes as f32;
    let frac = |bytes: u64| -> f32 { (bytes as f32 / total).clamp(0.0, 1.0) };

    let bar = div()
        .w_full()
        .h(px(28.0))
        .border_1()
        .border_color(p.ink)
        .rounded(px(2.0))
        .overflow_hidden()
        .flex()
        .child(
            div()
                .h_full()
                .w(relative(frac(seg.fat_kept_bytes)))
                .bg(p.segment_fat_used),
        )
        .child(
            div()
                .h_full()
                .w(relative(frac(seg.fat_relocated_bytes)))
                .bg(p.segment_fat_relocate),
        )
        .child(
            div()
                .h_full()
                .w(relative(frac(seg.fat_free_bytes)))
                .bg(p.segment_fat_free),
        )
        .child(div().h_full().w(relative(frac(seg.ios_new_bytes))).bg(p.kapton))
        .child(div().h_full().w(relative(frac(seg.other_bytes))).bg(p.segment_other));

    let legend = div()
        .w_full()
        .flex()
        .flex_wrap()
        .gap(px(14.0))
        .child(legend_swatch(
            "FAT32 kept",
            format_bytes(seg.fat_kept_bytes),
            p.segment_fat_used,
            &mono,
            p,
        ))
        .child(legend_swatch(
            "Relocated tail",
            format_bytes(seg.fat_relocated_bytes),
            p.segment_fat_relocate,
            &mono,
            p,
        ))
        .child(legend_swatch(
            "FAT32 free",
            format_bytes(seg.fat_free_bytes),
            p.segment_fat_free,
            &mono,
            p,
        ))
        .child(legend_swatch(
            "New iOS APFS",
            format_gib(seg.ios_new_bytes),
            p.kapton,
            &mono,
            p,
        ))
        .child(legend_swatch(
            "emuMMC / other",
            format_bytes(seg.other_bytes),
            p.segment_other,
            &mono,
            p,
        ));

    let metrics = div()
        .w_full()
        .flex()
        .gap(px(10.0))
        .child(metric_plate(
            "NEW IOS CONTAINER",
            format_gib(seg.ios_new_bytes),
            "16 MiB AU aligned",
            true,
            &mono,
            p,
        ))
        .child(metric_plate(
            "HORIZON FAT32 AFTER",
            format_bytes(seg.remaining_fat_bytes()),
            &format!("{} free remaining", format_bytes(seg.fat_free_bytes)),
            false,
            &mono,
            p,
        ))
        .child(metric_plate(
            "TAIL DATA TO RELOCATE",
            format_bytes(seg.fat_relocated_bytes),
            "Journaled before shrink",
            false,
            &mono,
            p,
        ));

    let presets = div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .children(PRESET_GIBS.iter().map(|&gib| {
            let bytes = gib * GIB;
            let in_range = bytes >= constraints.min_bytes && bytes <= constraints.max_bytes;
            let active = state.ios_size_bytes == bytes;
            let mut btn = Button::new(("preset-gib", gib as usize))
                .compact()
                .label(format!("{gib} GiB"))
                .disabled(!in_range)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_ios_size(bytes, window, cx);
                }));
            btn = if active { btn.primary() } else { btn.outline() };
            btn
        }));

    let steppers = div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(
            Button::new("step-minus-1g")
                .outline()
                .compact()
                .label("-1 GiB")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.adjust_ios_size(-(COARSE_STEP_BYTES as i64), window, cx);
                })),
        )
        .child(
            Button::new("step-minus-16m")
                .outline()
                .compact()
                .label("-16 MiB")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.adjust_ios_size(-(FINE_STEP_BYTES as i64), window, cx);
                })),
        )
        .child(
            Button::new("step-plus-16m")
                .outline()
                .compact()
                .label("+16 MiB")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.adjust_ios_size(FINE_STEP_BYTES as i64, window, cx);
                })),
        )
        .child(
            Button::new("step-plus-1g")
                .outline()
                .compact()
                .label("+1 GiB")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.adjust_ios_size(COARSE_STEP_BYTES as i64, window, cx);
                })),
        );

    let slider_panel = div()
        .w_full()
        .p(px(16.0))
        .bg(p.paper_2)
        .border_1()
        .border_color(p.rule)
        .rounded(px(2.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .items_baseline()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .child("ALLOCATION SIZE"),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(mono.clone())
                        .text_color(p.ink_2)
                        .child(format!(
                            "min {} · max {}",
                            format_gib(constraints.min_bytes),
                            format_gib(constraints.max_bytes)
                        )),
                ),
        )
        .child(Slider::new(slider))
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(presets)
                .child(steppers),
        );

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(18.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(section_header(
                    "DISK LAYOUT PREVIEW",
                    Some(format!("{} · /dev/{}", card.name, card.id).into()),
                    p,
                ))
                .child(bar)
                .child(legend),
        )
        .child(metrics)
        .child(slider_panel)
}

fn legend_swatch(label: &str, value: String, color: gpui::Hsla, mono: &SharedString, p: &Palette) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(div().w(px(10.0)).h(px(10.0)).bg(color).border_1().border_color(p.rule))
        .child(div().text_xs().text_color(p.body).child(label.to_owned()))
        .child(
            div()
                .text_xs()
                .font_family(mono.clone())
                .text_color(p.ink_2)
                .child(value),
        )
}

fn metric_plate(
    label: &str,
    value: String,
    note: &str,
    highlight: bool,
    mono: &SharedString,
    p: &Palette,
) -> impl IntoElement {
    let mut plate = div()
        .flex_1()
        .bg(p.paper)
        .border_1()
        .border_color(if highlight { p.ink } else { p.rule })
        .rounded(px(2.0))
        .overflow_hidden()
        .flex()
        .flex_col();

    if highlight {
        plate = plate.child(div().w_full().h(px(3.0)).bg(p.kapton));
    }

    plate.child(
        div()
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.ink_2)
                    .child(label.to_owned()),
            )
            .child(
                div()
                    .text_lg()
                    .font_family(mono.clone())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.ink)
                    .child(value),
            )
            .child(div().text_xs().text_color(p.ink_2).child(note.to_owned())),
    )
}

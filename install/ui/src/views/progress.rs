// SPDX-License-Identifier: GPL-3.0-or-later
use gpui::{Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, px, relative};
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::button::Button;

use crate::mock::{RunOutcome, SimulatedRun, StageStatus, WizardState, format_bytes, format_duration};
use crate::theme::{BalloonState, Palette, SquareMark, section_header, status_square, step_balloon, warning_plate};

use super::InstallerApp;

pub fn render_progress(state: &WizardState, p: &Palette, cx: &mut Context<InstallerApp>) -> impl IntoElement {
    let mono = cx.theme().mono_font_family.clone();
    let Some(run) = state.run.as_ref() else {
        return div().child("No simulated run active.");
    };

    let mut root = div().w_full().flex().flex_col().gap(px(18.0));

    match &run.outcome {
        RunOutcome::Running => {
            root = root.child(render_live_bar(run, &mono, p));
            root = root.child(render_stage_list(run, &mono, p));
            if run.irreversible_entered {
                root =
                    root.child(
                        div()
                            .w_full()
                            .px(px(14.0))
                            .py(px(10.0))
                            .bg(p.paper_2)
                            .border_1()
                            .border_color(p.ink)
                            .rounded(px(2.0))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(status_square(SquareMark::Active, p))
                            .child(div().text_xs().text_color(p.ink).child(
                                "Write phase active — cancellation locked until the simulated flush completes.",
                            )),
                    );
            }
        }
        RunOutcome::Done {
            ejected,
            preserved_note,
            next_steps,
        } => {
            root = root.child(render_done_plate(*ejected, preserved_note, next_steps, p));
            root = root.child(render_stage_list(run, &mono, p));
        }
        RunOutcome::Failed {
            title,
            message,
            failed_stage,
            card_state,
        } => {
            let body = div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(div().text_xs().text_color(p.body).child(message.clone()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().text_xs().text_color(p.ink_2).child("Failed stage:"))
                        .child(
                            div()
                                .text_xs()
                                .font_family(mono.clone())
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child(failed_stage.clone()),
                        ),
                )
                .child(
                    div()
                        .p(px(10.0))
                        .bg(p.paper_2)
                        .border_1()
                        .border_color(p.rule)
                        .rounded(px(2.0))
                        .text_xs()
                        .text_color(p.body)
                        .child(format!("Card state: {card_state}")),
                )
                .into_any_element();

            root = root.child(warning_plate(title.clone(), body, p));
            root = root.child(render_stage_list(run, &mono, p));
        }
        RunOutcome::Cancelled { message } => {
            let body = div()
                .text_xs()
                .text_color(p.body)
                .child(message.clone())
                .into_any_element();
            root = root.child(warning_plate("Simulation Cancelled", body, p));
            root = root.child(render_stage_list(run, &mono, p));
        }
    }

    root.child(render_log_drawer(run, state.show_logs, &mono, p, cx))
}

fn render_live_bar(run: &SimulatedRun, mono: &SharedString, p: &Palette) -> impl IntoElement {
    let pct = (run.overall_fraction() * 100.0).round() as u32;
    let active = run.active_stage();
    let stage_title = active.map_or("Finishing", |s| s.label);
    let detail = active.map_or("Finalizing", |s| s.detail.as_str());
    let stats = active.map_or_else(String::new, |s| {
        format!(
            "{} / {} · {}/s",
            format_bytes(s.done_bytes),
            format_bytes(s.total_bytes),
            format_bytes(s.speed_bytes_per_sec)
        )
    });

    div()
        .w_full()
        .p(px(16.0))
        .bg(p.paper_2)
        .border_1()
        .border_color(p.rule)
        .rounded(px(2.0))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_baseline()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .child(stage_title),
                )
                .child(
                    div()
                        .text_sm()
                        .font_family(mono.clone())
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .child(format!("{pct}%")),
                ),
        )
        .child(
            div()
                .w_full()
                .h(px(10.0))
                .bg(p.paper)
                .border_1()
                .border_color(p.ink)
                .rounded(px(2.0))
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(run.overall_fraction().clamp(0.0, 1.0)))
                        .bg(p.kapton),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(div().text_xs().text_color(p.body).child(detail.to_owned()))
                .child(
                    div()
                        .text_xs()
                        .font_family(mono.clone())
                        .text_color(p.ink_2)
                        .child(stats),
                ),
        )
}

fn render_stage_list(run: &SimulatedRun, mono: &SharedString, p: &Palette) -> impl IntoElement {
    let rows = div()
        .w_full()
        .flex()
        .flex_col()
        .children(run.stages.iter().map(|stage| {
            let mark = match stage.status {
                StageStatus::Done => SquareMark::Filled,
                StageStatus::Active => SquareMark::Active,
                StageStatus::Pending => SquareMark::Open,
                StageStatus::Failed => SquareMark::Failed,
            };
            let status_text = match stage.status {
                StageStatus::Done => "Done".to_owned(),
                StageStatus::Active => format!("{}%", (stage.fraction() * 100.0).round() as u32),
                StageStatus::Pending => "Queued".to_owned(),
                StageStatus::Failed => "Failed".to_owned(),
            };

            div()
                .w_full()
                .py(px(9.0))
                .border_b_1()
                .border_color(p.rule)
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
                                .text_xs()
                                .font_weight(if stage.status == StageStatus::Active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if stage.status == StageStatus::Pending {
                                    p.ink_2
                                } else {
                                    p.ink
                                })
                                .child(stage.label),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .text_xs()
                                .font_family(mono.clone())
                                .text_color(p.ink_2)
                                .child(format_duration(stage.elapsed)),
                        )
                        .child(
                            div()
                                .w(px(54.0))
                                .text_right()
                                .text_xs()
                                .font_family(mono.clone())
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if stage.status == StageStatus::Failed {
                                    p.danger_ink
                                } else {
                                    p.ink
                                })
                                .child(status_text),
                        ),
                )
        }));

    div()
        .w_full()
        .flex()
        .flex_col()
        .child(section_header("STAGES", Some("Simulated pipeline".into()), p))
        .child(rows)
}

fn render_done_plate(ejected: bool, preserved_note: &str, next_steps: &[String], p: &Palette) -> impl IntoElement {
    let steps = div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .children(next_steps.iter().enumerate().map(|(idx, step)| {
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(step_balloon(idx + 1, BalloonState::Current, p))
                .child(div().text_xs().text_color(p.ink).child(step.clone()))
        }));

    let body = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(status_square(SquareMark::Filled, p))
                .child(div().text_xs().text_color(p.body).child(if ejected {
                    format!("{preserved_note} Safe to eject.")
                } else {
                    preserved_note.to_owned()
                })),
        )
        .child(div().w_full().h(px(1.0)).bg(p.rule))
        .child(steps)
        .into_any_element();

    warning_plate("Simulated Installation Complete", body, p)
}

fn render_log_drawer(
    run: &SimulatedRun,
    expanded: bool,
    mono: &SharedString,
    p: &Palette,
    cx: &mut Context<InstallerApp>,
) -> impl IntoElement {
    let header = div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink_2)
                .child(format!("SIMULATION LOG ({} lines)", run.logs.len())),
        )
        .child(
            Button::new("toggle-logs-btn")
                .outline()
                .compact()
                .label(if expanded { "Hide Log" } else { "Show Log" })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.show_logs = !this.state.show_logs;
                    cx.notify();
                })),
        );

    let mut container = div().w_full().flex().flex_col().gap(px(8.0)).child(header);
    if expanded {
        container = container.child(
            div()
                .w_full()
                .p(px(12.0))
                .bg(p.paper_2)
                .border_1()
                .border_color(p.rule)
                .rounded(px(2.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .children(run.logs.iter().map(|line| {
                    div()
                        .text_xs()
                        .font_family(mono.clone())
                        .text_color(p.body)
                        .child(line.clone())
                })),
        );
    }
    container
}

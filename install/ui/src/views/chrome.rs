// SPDX-License-Identifier: GPL-3.0-or-later
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, px,
};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{ActiveTheme, Disableable, TitleBar};

use crate::mock::{DemoScenario, RunOutcome, WizardStep};
use crate::theme::{BalloonState, Palette, SquareMark, brand_mark, status_square, step_balloon};

use super::InstallerApp;

pub fn render_header(app: &InstallerApp, p: &Palette, cx: &mut Context<InstallerApp>) -> impl IntoElement {
    let mono = cx.theme().mono_font_family.clone();
    let scenario_pills = div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .children(DemoScenario::ALL.iter().enumerate().map(|(idx, &scenario)| {
            let active = app.state.scenario == scenario;
            div()
                .id(("scenario-pill", idx))
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(2.0))
                .border_1()
                .border_color(if active { p.ink } else { p.rule })
                .bg(if active { p.kapton } else { p.paper })
                .text_color(if active { p.kapton_ink } else { p.ink_2 })
                .text_xs()
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .cursor_pointer()
                .hover(|s| if active { s } else { s.bg(p.paper_2).text_color(p.ink) })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_scenario(scenario, window, cx);
                }))
                .child(scenario.label())
        }));

    div()
        .w_full()
        .flex()
        .flex_col()
        .child(
            TitleBar::new().child(
                div()
                    .w_full()
                    .pr(px(12.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.ink)
                                    .child("ios-on-switch-lmao"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_family(mono.clone())
                                    .text_color(p.ink_2)
                                    .child("· Switch OLED Installer"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(status_square(SquareMark::Open, p))
                            .child(
                                div()
                                    .text_xs()
                                    .font_family(mono.clone())
                                    .text_color(p.ink_2)
                                    .child("SIMULATED · NO DISK I/O"),
                            ),
                    ),
            ),
        )
        .child(
            div()
                .w_full()
                .px(px(18.0))
                .py(px(10.0))
                .bg(p.paper)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div().flex().items_center().gap(px(10.0)).child(brand_mark(28.0)).child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.ink)
                                    .child("microSD Setup Manual"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.ink_2)
                                    .child("Mock sandbox — switch scenarios to test every state"),
                            ),
                    ),
                )
                .child(
                    div().flex().items_center().gap(px(10.0)).child(scenario_pills).child(
                        Button::new("theme-toggle-btn")
                            .outline()
                            .compact()
                            .label(if app.dark { "Light" } else { "Dark" })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_theme(cx);
                            })),
                    ),
                ),
        )
        .child(div().w_full().h(px(3.0)).bg(p.kapton))
}

pub fn render_sidebar(app: &InstallerApp, p: &Palette, cx: &mut Context<InstallerApp>) -> impl IntoElement {
    let steps = app.state.visible_steps();
    let current_idx = steps.iter().position(|s| *s == app.state.step).unwrap_or(0);
    let locked = app.state.step == WizardStep::Progress;

    let items = steps.iter().enumerate().map(|(idx, &step)| {
        let balloon_state = if idx < current_idx {
            BalloonState::Done
        } else if idx == current_idx {
            BalloonState::Current
        } else {
            BalloonState::Upcoming
        };
        let clickable = !locked && idx < current_idx;
        let is_last = idx + 1 == steps.len();

        let mut row = div()
            .id(("step-nav", idx))
            .w_full()
            .px(px(10.0))
            .py(px(6.0))
            .rounded(px(2.0))
            .flex()
            .items_start()
            .gap(px(12.0));

        if clickable {
            row = row
                .cursor_pointer()
                .hover(|s| s.bg(p.paper))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.jump_to_step(step);
                    cx.notify();
                }));
        }

        let rail = div()
            .flex()
            .flex_col()
            .items_center()
            .child(step_balloon(idx + 1, balloon_state, p))
            .children((!is_last).then(|| div().w(px(1.0)).h(px(22.0)).bg(p.rule)));

        let label = div()
            .pt(px(4.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .text_xs()
                    .font_weight(if idx == current_idx {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if idx <= current_idx { p.ink } else { p.ink_2 })
                    .child(step.title()),
            )
            .child(div().text_xs().text_color(p.ink_2).child(if idx < current_idx {
                "Complete"
            } else if idx == current_idx {
                "Current"
            } else {
                "Pending"
            }));

        row.child(rail).child(label)
    });

    let mono = cx.theme().mono_font_family.clone();
    let card_hint = app
        .state
        .selected_card()
        .map(|c| format!("/dev/{}", c.id))
        .unwrap_or_else(|| "none".to_owned());

    div()
        .w(px(224.0))
        .flex_shrink_0()
        .h_full()
        .bg(p.paper_2)
        .border_r_1()
        .border_color(p.rule)
        .px(px(12.0))
        .py(px(18.0))
        .flex()
        .flex_col()
        .justify_between()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .px(px(10.0))
                        .pb(px(10.0))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink_2)
                        .child("PROCEDURE"),
                )
                .children(items),
        )
        .child(
            div()
                .mx(px(6.0))
                .pt(px(12.0))
                .border_t_1()
                .border_color(p.rule)
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_xs()
                        .font_family(mono.clone())
                        .text_color(p.ink_2)
                        .child(format!("mode: {}", app.state.mode.label())),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(mono)
                        .text_color(p.ink_2)
                        .child(format!("card: {card_hint}")),
                ),
        )
}

pub fn render_footer(app: &InstallerApp, p: &Palette, cx: &mut Context<InstallerApp>) -> impl IntoElement {
    let step = app.state.step;
    let can_back = step != WizardStep::Setup && step != WizardStep::Progress;

    let mut left = div().flex().items_center().gap(px(8.0));
    if can_back {
        left = left.child(
            Button::new("wizard-back-btn")
                .outline()
                .label("Back")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.prev_step();
                    cx.notify();
                })),
        );
    }

    let mut right = div().flex().items_center().gap(px(8.0));
    match step {
        WizardStep::Progress => match app.state.run.as_ref().map(|r| &r.outcome) {
            Some(RunOutcome::Running) => {
                let locked = app.state.run.as_ref().is_some_and(|r| r.irreversible_entered);
                right = right.child(
                    Button::new("cancel-run-btn")
                        .outline()
                        .label(if locked { "Write Locked" } else { "Cancel" })
                        .disabled(locked)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.cancel_simulation(cx);
                        })),
                );
            }
            Some(RunOutcome::Done { .. }) => {
                right = right.child(Button::new("done-restart-btn").primary().label("Start Over").on_click(
                    cx.listener(|this, _, window, cx| {
                        this.restart_wizard(window, cx);
                    }),
                ));
            }
            Some(RunOutcome::Failed { .. }) => {
                right = right
                    .child(
                        Button::new("fail-restart-btn")
                            .outline()
                            .label("Start Over")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.restart_wizard(window, cx);
                            })),
                    )
                    .child(
                        Button::new("fail-retry-btn")
                            .primary()
                            .label("Retry Simulation")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.retry_simulation(cx);
                            })),
                    );
            }
            Some(RunOutcome::Cancelled { .. }) | None => {
                right = right
                    .child(
                        Button::new("cancel-review-btn")
                            .outline()
                            .label("Back to Review")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.state.step = WizardStep::Confirm;
                                this.state.run = None;
                                this.clear_confirm_input(window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("cancel-restart-btn")
                            .primary()
                            .label("Start Over")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.restart_wizard(window, cx);
                            })),
                    );
            }
        },
        _ => {
            let cta_label = if step == WizardStep::Confirm {
                "Start Simulated Install"
            } else {
                "Continue"
            };
            right = right.child(
                Button::new("wizard-next-btn")
                    .primary()
                    .label(cta_label)
                    .disabled(!app.state.can_advance())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.advance_step(window, cx);
                    })),
            );
        }
    }

    div()
        .w_full()
        .px(px(24.0))
        .py(px(12.0))
        .bg(p.paper)
        .border_t_1()
        .border_color(p.rule)
        .flex()
        .items_center()
        .justify_between()
        .child(left)
        .child(right)
}

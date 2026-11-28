// SPDX-License-Identifier: GPL-3.0-or-later
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, img,
    px,
};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{Disableable, TitleBar};

use crate::mock::{DemoScenario, RunOutcome, WizardStep};
use crate::theme::{Palette, StatusMark, status_mark};

use super::InstallerApp;

pub fn render_header(app: &InstallerApp, p: &Palette, cx: &mut Context<InstallerApp>) -> impl IntoElement {
    let title = TitleBar::new().child(
        div()
            .w_full()
            .pr(px(10.0))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.ink)
                    .child("Switch OLED Installer"),
            )
            .child(
                Button::new("simulation-options")
                    .ghost()
                    .compact()
                    .label("Simulation options")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_simulation_controls = !this.show_simulation_controls;
                        cx.notify();
                    })),
            ),
    );
    let mut header = div().w_full().flex().flex_col().flex_shrink_0().child(title);
    if app.show_simulation_controls {
        let scenarios = DemoScenario::ALL.into_iter().enumerate().map(|(idx, scenario)| {
            let button = Button::new(("scenario", idx))
                .compact()
                .label(scenario.label())
                .on_click(cx.listener(move |this, _, window, cx| this.set_scenario(scenario, window, cx)));
            if scenario == app.state.scenario {
                button.primary()
            } else {
                button.outline()
            }
        });
        header = header.child(
            div()
                .w_full()
                .px(px(16.0))
                .py(px(8.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .border_b_1()
                .border_color(p.rule)
                .bg(p.paper_2)
                .children(scenarios)
                .child(div().flex_1())
                .child(
                    Button::new("theme-toggle-btn")
                        .outline()
                        .compact()
                        .label(if app.dark {
                            "Light appearance"
                        } else {
                            "Dark appearance"
                        })
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_theme(cx))),
                ),
        );
    }
    header
}

pub fn render_sidebar(app: &InstallerApp, p: &Palette, cx: &mut Context<InstallerApp>) -> impl IntoElement {
    let steps = app.state.visible_steps();
    let current = steps.iter().position(|step| *step == app.state.step).unwrap_or(0);
    let items = steps.into_iter().enumerate().map(|(idx, step)| {
        let active = idx == current;
        let mut row = div()
            .id(("step-nav", idx))
            .w_full()
            .rounded(px(8.0))
            .px(px(12.0))
            .py(px(8.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .text_sm()
            .text_color(if active { p.ink } else { p.ink_2 });
        if active {
            row = row.bg(p.selected).font_weight(FontWeight::SEMIBOLD);
        } else if idx < current && app.state.step != WizardStep::Progress {
            row = row
                .cursor_pointer()
                .hover(|s| s.bg(p.paper_2))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.jump_to_step(step);
                    cx.notify();
                }));
        }
        let mark = if active {
            StatusMark::Active
        } else if idx < current {
            StatusMark::Filled
        } else {
            StatusMark::Open
        };
        row.child(status_mark(mark, p)).child(step.label())
    });
    div()
        .w(px(224.0))
        .flex_shrink_0()
        .h_full()
        .bg(p.sidebar)
        .border_r_1()
        .border_color(p.rule)
        .px(px(18.0))
        .py(px(30.0))
        .flex()
        .flex_col()
        .gap(px(20.0))
        .child(div().px(px(10.0)).child(img(app.brand_mark.clone()).size(px(78.0))))
        .child(
            div()
                .px(px(10.0))
                .text_xl()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink)
                .child("microSD setup"),
        )
        .child(div().w_full().h(px(1.0)).bg(p.rule))
        .child(div().flex().flex_col().gap(px(4.0)).children(items))
}

pub fn render_footer(app: &InstallerApp, p: &Palette, cx: &mut Context<InstallerApp>) -> impl IntoElement {
    let step = app.state.step;
    let can_back = step != WizardStep::Setup && step != WizardStep::Progress;

    let steps = app.state.visible_steps();
    let index = steps.iter().position(|s| *s == step).unwrap_or(0) + 1;
    let left = div()
        .text_xs()
        .text_color(p.ink_2)
        .child(format!("Step {index} of {}", steps.len()));
    let mut right = div().flex().items_center().gap(px(8.0));
    if can_back {
        right = right.child(
            Button::new("wizard-back-btn")
                .outline()
                .label("Back")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.prev_step();
                    cx.notify();
                })),
        );
    }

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

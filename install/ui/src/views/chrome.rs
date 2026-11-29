// SPDX-License-Identifier: GPL-3.0-or-later
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, img,
    px,
};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{ActiveTheme, Disableable, TitleBar};

#[cfg(feature = "mock")]
use crate::mock::DemoScenario;
use crate::mock::{RunOutcome, WizardStep};
use crate::theme::Palette;

use super::InstallerApp;

#[cfg(feature = "mock")]
pub fn render_header(app: &InstallerApp, p: &Palette, cx: &mut Context<InstallerApp>) -> impl IntoElement {
    let title = TitleBar::new().child(div().w_full().pr(px(10.0)).flex().items_center().justify_end().child({
        let sim_btn = Button::new("simulation-options")
            .compact()
            .label("Simulation options")
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_simulation_controls = !this.show_simulation_controls;
                cx.notify();
            }));
        if app.show_simulation_controls {
            sim_btn.outline()
        } else {
            sim_btn.ghost()
        }
    }));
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
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .border_b_1()
                .border_color(p.rule)
                .bg(p.titlebar)
                .children(scenarios)
                .child(div().flex_1().min_w(px(8.0)))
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

#[cfg(not(feature = "mock"))]
pub fn render_header(_app: &InstallerApp, _p: &Palette, _cx: &mut Context<InstallerApp>) -> impl IntoElement {
    div().w_full().flex().flex_col().flex_shrink_0().child(TitleBar::new())
}

pub fn render_sidebar(app: &InstallerApp, p: &Palette, cx: &mut Context<InstallerApp>) -> impl IntoElement {
    let mono = cx.theme().mono_font_family.clone();
    let steps = app.state.visible_steps();
    let current = steps.iter().position(|step| *step == app.state.step).unwrap_or(0);
    let rejected = app.state.rejection.is_some();
    let items = steps.into_iter().enumerate().map(|(idx, step)| {
        let active = idx == current;
        let done = idx < current;
        let num_label = format!("{:02}", idx + 1);
        let mut row = div()
            .id(("step-nav", idx))
            .w_full()
            .rounded(px(9.0))
            .px(px(12.0))
            .py(px(8.0))
            .border_1()
            .border_color(if active {
                if rejected { p.danger_ink } else { p.rule_strong }
            } else {
                p.sidebar
            })
            .flex()
            .items_center()
            .gap(px(10.0))
            .text_sm()
            .text_color(if active {
                p.ink
            } else if done {
                p.body
            } else {
                p.ink_2
            });

        if active {
            row = row
                .bg(if rejected { p.rose_soft } else { p.selected })
                .font_weight(FontWeight::SEMIBOLD);
        } else if done && app.state.step != WizardStep::Progress {
            row = row
                .cursor_pointer()
                .hover(|s| s.bg(p.paper_2))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.jump_to_step(step);
                    cx.notify();
                }));
        } else if !done {
            row = row.opacity(0.68);
        }

        let index_color = if active && rejected {
            p.danger_ink
        } else if active {
            p.rose_ink
        } else if done {
            p.iris
        } else {
            p.ink_2
        };

        row.child(
            div()
                .w(px(20.0))
                .font_family(mono.clone())
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(index_color)
                .child(num_label),
        )
        .child(step.label())
    });

    div()
        .w(px(228.0))
        .flex_shrink_0()
        .h_full()
        .bg(p.sidebar)
        .border_r_1()
        .border_color(p.rule)
        .px(px(16.0))
        .py(px(22.0))
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(
            div()
                .px(px(4.0))
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(img(app.brand_mark.clone()).size(px(44.0)).rounded(px(10.0)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child("Switch iPadOS"),
                        )
                        .child(div().text_xs().text_color(p.ink_2).child("Installer")),
                ),
        )
        .child(div().w_full().h(px(1.0)).bg(p.rule))
        .child(div().flex().flex_col().gap(px(4.0)).children(items))
}

pub fn render_footer(app: &InstallerApp, p: &Palette, cx: &mut Context<InstallerApp>) -> impl IntoElement {
    let step = app.state.step;
    let rejected = app.state.rejection.is_some();
    let can_back = (step != WizardStep::Model || rejected) && step != WizardStep::Progress;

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
        WizardStep::Progress => {
            match app.state.run.as_ref().map(|r| &r.outcome) {
                Some(RunOutcome::Running) => {
                    let locked = app.state.run.as_ref().is_some_and(|r| r.irreversible_entered);
                    right = right.child(
                        Button::new("cancel-run-btn")
                            .outline()
                            .label("Cancel")
                            .disabled(locked)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cancel_install(cx);
                            })),
                    );
                }
                Some(RunOutcome::Done { .. }) => {
                    right = right
                        .child(
                            Button::new("done-restart-btn")
                                .outline()
                                .label("Start Over")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.restart_wizard(window, cx);
                                })),
                        )
                        .child(
                            Button::new("done-finish-btn")
                                .primary()
                                .label("Finish")
                                .on_click(cx.listener(|_, _, _, cx| {
                                    cx.quit();
                                })),
                        );
                }
                Some(RunOutcome::Failed { .. }) => {
                    right =
                        right
                            .child(
                                Button::new("fail-restart-btn")
                                    .outline()
                                    .label("Start Over")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.restart_wizard(window, cx);
                                    })),
                            )
                            .child(Button::new("fail-retry-btn").primary().label("Retry Install").on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.retry_install(cx);
                                }),
                            ));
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
            }
        }
        _ if rejected => {}
        _ => {
            let cta_label = if step == WizardStep::Confirm {
                "Start Install"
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
        .px(px(28.0))
        .py(px(14.0))
        .bg(p.paper)
        .border_t_1()
        .border_color(p.rule)
        .flex()
        .items_center()
        .justify_end()
        .child(right)
}

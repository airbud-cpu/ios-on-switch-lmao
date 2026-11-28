// SPDX-License-Identifier: GPL-3.0-or-later
mod card;
mod chrome;
mod confirm;
mod progress;
mod setup;
mod size;

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AppContext, Context, Entity, FontWeight, IntoElement, ParentElement, Render, RenderImage, Styled, Subscription,
    Task, Window, div, px,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::slider::{SliderEvent, SliderState};

use crate::mock::{DemoScenario, GIB, Mode, WizardState, WizardStep};
use crate::theme::{Palette, apply_installer_theme};

pub struct InstallerApp {
    pub(crate) state: WizardState,
    brand_mark: Arc<RenderImage>,
    pub(crate) dark: bool,
    pub(crate) show_simulation_controls: bool,
    confirm_input: Entity<InputState>,
    size_slider: Entity<SliderState>,
    _confirm_sub: Subscription,
    _slider_sub: Subscription,
    sim_task: Option<Task<()>>,
}

impl InstallerApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let brand_mark = cx
            .svg_renderer()
            .render_single_frame(include_bytes!("../../../../.github/logo.svg"), 1.0)
            .expect("render bundled project mark");
        window.set_window_title("Switch OLED Installer");
        let dark = true;
        apply_installer_theme(dark, cx);
        let state = WizardState::new(DemoScenario::Standard);

        let confirm_input = cx.new(|cx| InputState::new(window, cx).placeholder("Type device name (e.g. disk4)"));
        let confirm_sub = cx.subscribe_in(&confirm_input, window, |this, input, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                this.state.confirm_text = input.read(cx).value().to_string();
                cx.notify();
            }
        });

        let (size_slider, slider_sub) = build_size_slider(&state, window, cx);

        Self {
            state,
            brand_mark,
            dark,
            show_simulation_controls: false,
            confirm_input,
            size_slider,
            _confirm_sub: confirm_sub,
            _slider_sub: slider_sub,
            sim_task: None,
        }
    }

    pub(crate) fn select_mode(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        self.state.select_mode(mode);
        self.rebuild_size_slider(window, cx);
        cx.notify();
    }

    pub(crate) fn select_card(&mut self, card_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.state.select_card(card_id);
        self.clear_confirm_input(window, cx);
        self.rebuild_size_slider(window, cx);
        cx.notify();
    }

    pub(crate) fn choose_resume_journal(&mut self, card_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.state.choose_resume_journal(card_id);
        self.clear_confirm_input(window, cx);
        cx.notify();
    }

    pub(crate) fn set_ios_size(&mut self, bytes: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.state.set_ios_size(bytes);
        let gib = (self.state.ios_size_bytes as f64 / GIB as f64) as f32;
        self.size_slider.update(cx, |s, cx| s.set_value(gib, window, cx));
        cx.notify();
    }

    pub(crate) fn adjust_ios_size(&mut self, delta: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.state.adjust_ios_size(delta);
        let gib = (self.state.ios_size_bytes as f64 / GIB as f64) as f32;
        self.size_slider.update(cx, |s, cx| s.set_value(gib, window, cx));
        cx.notify();
    }

    pub(crate) fn rescan_cards(&mut self, cx: &mut Context<Self>) {
        let scenario = self.state.scenario;
        self.state.cards = crate::mock::demo_cards(scenario);
        cx.notify();
    }

    pub(crate) fn insert_demo_cards(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.insert_demo_cards();
        self.rebuild_size_slider(window, cx);
        cx.notify();
    }

    pub(crate) fn set_scenario(&mut self, scenario: DemoScenario, window: &mut Window, cx: &mut Context<Self>) {
        self.sim_task = None;
        self.state.set_scenario(scenario);
        self.clear_confirm_input(window, cx);
        self.rebuild_size_slider(window, cx);
        cx.notify();
    }

    pub(crate) fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        self.dark = !self.dark;
        apply_installer_theme(self.dark, cx);
        cx.notify();
    }

    pub(crate) fn clear_confirm_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.confirm_text.clear();
        self.confirm_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
        });
    }

    fn rebuild_size_slider(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (slider, sub) = build_size_slider(&self.state, window, cx);
        self.size_slider = slider;
        self._slider_sub = sub;
    }

    pub(crate) fn advance_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prev = self.state.step;
        self.state.next_step();
        if self.state.step == WizardStep::Confirm && prev != WizardStep::Confirm {
            self.clear_confirm_input(window, cx);
        } else if self.state.step == WizardStep::Progress {
            self.spawn_simulation_loop(cx);
        }
        cx.notify();
    }

    pub(crate) fn retry_simulation(&mut self, cx: &mut Context<Self>) {
        self.state.start_run();
        self.spawn_simulation_loop(cx);
        cx.notify();
    }

    pub(crate) fn cancel_simulation(&mut self, cx: &mut Context<Self>) {
        if let Some(run) = self.state.run.as_mut()
            && run.cancel()
        {
            self.sim_task = None;
            cx.notify();
        }
    }

    pub(crate) fn restart_wizard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sim_task = None;
        self.state.restart();
        self.clear_confirm_input(window, cx);
        self.rebuild_size_slider(window, cx);
        cx.notify();
    }

    fn spawn_simulation_loop(&mut self, cx: &mut Context<Self>) {
        let tick_interval = Duration::from_millis(120);
        self.sim_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(tick_interval).await;
                let keep_going = this
                    .update(cx, |app, cx| {
                        let mode = app.state.mode;
                        let cont = app.state.run.as_mut().is_some_and(|run| run.tick(tick_interval, mode));
                        cx.notify();
                        cont
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        }));
    }
}

impl Render for InstallerApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::for_mode(self.dark);
        let step = self.state.step;

        let body = match step {
            WizardStep::Setup => setup::render_setup(&self.state, &p, cx).into_any_element(),
            WizardStep::Card => card::render_card_picker(&self.state, &p, cx).into_any_element(),
            WizardStep::Size => size::render_size_config(&self.state, &self.size_slider, &p, cx).into_any_element(),
            WizardStep::Confirm => confirm::render_confirm(&self.state, &self.confirm_input, &p, cx).into_any_element(),
            WizardStep::Progress => progress::render_progress(&self.state, &p, cx).into_any_element(),
        };

        let main_pane = div()
            .flex_1()
            .h_full()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div().flex_1().min_h_0().overflow_y_scrollbar().child(
                    div()
                        .w_full()
                        .max_w(px(900.0))
                        .px(px(28.0))
                        .py(px(30.0))
                        .flex()
                        .flex_col()
                        .gap(px(18.0))
                        .child(
                            div()
                                .pb(px(12.0))
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(px(30.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.ink)
                                        .child(step.title()),
                                )
                                .child(div().text_sm().text_color(p.ink_2).child(step.subtitle())),
                        )
                        .child(body),
                ),
            )
            .child(chrome::render_footer(self, &p, cx));

        div()
            .size_full()
            .bg(p.paper)
            .text_color(p.ink)
            .flex()
            .flex_col()
            .child(chrome::render_header(self, &p, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .child(chrome::render_sidebar(self, &p, cx))
                    .child(main_pane),
            )
    }
}

fn build_size_slider(
    state: &WizardState,
    window: &mut Window,
    cx: &mut Context<InstallerApp>,
) -> (Entity<SliderState>, Subscription) {
    let (min_gib, max_gib) = state
        .selected_card()
        .and_then(|c| c.size_constraints.as_ref())
        .map_or((16.0_f32, 256.0_f32), |c| {
            ((c.min_bytes / GIB) as f32, (c.max_bytes / GIB).max(16) as f32)
        });
    let current_gib = ((state.ios_size_bytes as f64 / GIB as f64) as f32).clamp(min_gib, max_gib);

    let slider = cx.new(|_| {
        SliderState::new()
            .min(min_gib)
            .max(max_gib)
            .step(1.0)
            .default_value(current_gib)
    });
    let sub = cx.subscribe_in(&slider, window, |this, _, event: &SliderEvent, _, cx| {
        let (SliderEvent::Change(val) | SliderEvent::Release(val)) = event;
        let bytes = (val.start().round().max(1.0) as u64).saturating_mul(GIB);
        this.state.set_ios_size(bytes);
        cx.notify();
    });
    (slider, sub)
}

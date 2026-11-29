// SPDX-License-Identifier: GPL-3.0-or-later
mod card;
mod chrome;
mod confirm;
mod console;
mod log_console;
mod progress;
mod setup;
mod size;

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AppContext, ClipboardItem, Context, Entity, FontWeight, IntoElement, ParentElement, Render, RenderImage,
    ScrollHandle, Styled, Subscription, Task, Window, div, px, size,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::slider::{SliderEvent, SliderState};

#[cfg(not(feature = "mock"))]
use crate::disk_watch::probe_host_space;
use crate::disk_watch::{WakeSignal, default_cache_dir, probe_live_cards};
use crate::mock::{DemoScenario, GIB, HardmodStatus, Mode, SwitchModel, WizardState, WizardStep};
use crate::theme::{Palette, apply_installer_theme};
use crate::{WINDOW_MAX_HEIGHT, WINDOW_MAX_WIDTH, WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH};

pub struct InstallerApp {
    pub(crate) state: WizardState,
    brand_mark: Arc<RenderImage>,
    pub(crate) dark: bool,
    #[cfg(feature = "mock")]
    pub(crate) show_simulation_controls: bool,
    confirm_input: Entity<InputState>,
    size_slider: Entity<SliderState>,
    log_scroll: ScrollHandle,
    last_log_count: usize,
    pub(crate) log_copied: bool,
    _confirm_sub: Subscription,
    _slider_sub: Subscription,
    _bounds_sub: Subscription,
    _disk_watcher: Option<switch_disk::Watcher>,
    _disk_watch_task: Task<()>,
    run_task: Option<Task<()>>,
}

impl InstallerApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let brand_mark = cx
            .svg_renderer()
            .render_single_frame(include_bytes!("../../../../.github/logo.svg"), 1.0)
            .expect("render bundled project mark");
        window.set_window_title("Switch iPadOS Installer");
        let dark = true;
        apply_installer_theme(dark, cx);
        #[cfg(feature = "mock")]
        let initial_scenario = DemoScenario::Standard;
        #[cfg(not(feature = "mock"))]
        let initial_scenario = DemoScenario::NoCards;
        let state = WizardState::new(initial_scenario);

        let confirm_input = cx.new(|cx| InputState::new(window, cx).placeholder("Enter device name"));
        let confirm_sub = cx.subscribe_in(&confirm_input, window, |this, input, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                this.state.confirm_text = input.read(cx).value().to_string();
                cx.notify();
            }
        });

        let (size_slider, slider_sub) = build_size_slider(&state, window, cx);
        let bounds_sub = cx.observe_window_bounds(window, |_, window, cx| {
            if window.is_fullscreen() {
                return;
            }
            let current = window.viewport_size();
            let clamped_w = current.width.clamp(px(WINDOW_MIN_WIDTH), px(WINDOW_MAX_WIDTH));
            let clamped_h = current.height.clamp(px(WINDOW_MIN_HEIGHT), px(WINDOW_MAX_HEIGHT));
            if (current.width - clamped_w).abs() > px(0.5) || (current.height - clamped_h).abs() > px(0.5) {
                window.defer(cx, move |window, _| {
                    window.resize(size(clamped_w, clamped_h));
                });
            }
        });

        let wake = WakeSignal::default();
        let disk_signal = wake.clone();
        let disk_watcher = switch_disk::watch(move |_| {
            disk_signal.notify();
        })
        .ok();
        wake.notify();

        let disk_watch_task = cx.spawn_in(window, async move |this, cx| {
            loop {
                wake.wait().await;
                cx.background_executor().timer(Duration::from_millis(150)).await;
                let (live, cache_path, host_avail) = cx
                    .background_executor()
                    .spawn(async {
                        let cache_dir = default_cache_dir();
                        let avail = check_host_space(&cache_dir);
                        (probe_live_cards(), cache_dir.display().to_string(), avail)
                    })
                    .await;
                let alive = this
                    .update_in(cx, |app, window, cx| {
                        app.state.sync_live_cards(live);
                        app.state.set_host_space(cache_path, host_avail);
                        app.rebuild_size_slider(window, cx);
                        cx.notify();
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        });

        Self {
            state,
            brand_mark,
            dark,
            #[cfg(feature = "mock")]
            show_simulation_controls: false,
            confirm_input,
            size_slider,
            log_scroll: ScrollHandle::new(),
            last_log_count: 0,
            log_copied: false,
            _confirm_sub: confirm_sub,
            _slider_sub: slider_sub,
            _bounds_sub: bounds_sub,
            _disk_watcher: disk_watcher,
            _disk_watch_task: disk_watch_task,
            run_task: None,
        }
    }

    pub(crate) fn select_model(&mut self, model: SwitchModel, cx: &mut Context<Self>) {
        self.state.select_model(model);
        cx.notify();
    }

    pub(crate) fn select_hardmod(&mut self, status: HardmodStatus, cx: &mut Context<Self>) {
        self.state.select_hardmod(status);
        cx.notify();
    }

    pub(crate) fn dismiss_rejection(&mut self, cx: &mut Context<Self>) {
        self.state.dismiss_rejection();
        cx.notify();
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

    pub(crate) fn refresh_host_space(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let (cache_path, host_avail) = cx
                .background_executor()
                .spawn(async {
                    let cache_dir = default_cache_dir();
                    let avail = check_host_space(&cache_dir);
                    (cache_dir.display().to_string(), avail)
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.state.set_host_space(cache_path, host_avail);
                cx.notify();
            });
        })
        .detach();
    }

    #[cfg(feature = "mock")]
    pub(crate) fn set_scenario(&mut self, scenario: DemoScenario, window: &mut Window, cx: &mut Context<Self>) {
        self.run_task = None;
        self.state.set_scenario(scenario);
        self.clear_confirm_input(window, cx);
        self.rebuild_size_slider(window, cx);
        self.refresh_host_space(cx);
        cx.notify();
    }

    #[cfg(feature = "mock")]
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

    pub(crate) fn copy_logs(&mut self, cx: &mut Context<Self>) {
        if let Some(run) = self.state.run.as_ref() {
            cx.write_to_clipboard(ClipboardItem::new_string(run.logs.join("\n")));
            self.log_copied = true;
            cx.notify();
        }
    }

    pub(crate) fn advance_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prev = self.state.step;
        self.state.next_step();
        if self.state.step == WizardStep::Setup && prev != WizardStep::Setup {
            self.refresh_host_space(cx);
        } else if self.state.step == WizardStep::Confirm && prev != WizardStep::Confirm {
            self.clear_confirm_input(window, cx);
            self.refresh_host_space(cx);
        } else if self.state.step == WizardStep::Progress {
            self.reset_log_view();
            self.spawn_run_loop(cx);
        }
        cx.notify();
    }

    pub(crate) fn retry_install(&mut self, cx: &mut Context<Self>) {
        self.state.start_run();
        self.reset_log_view();
        self.spawn_run_loop(cx);
        cx.notify();
    }

    pub(crate) fn cancel_install(&mut self, cx: &mut Context<Self>) {
        if let Some(run) = self.state.run.as_mut()
            && run.cancel()
        {
            self.run_task = None;
            self.follow_new_logs();
            cx.notify();
        }
    }

    pub(crate) fn restart_wizard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run_task = None;
        self.state.restart();
        self.reset_log_view();
        self.clear_confirm_input(window, cx);
        self.rebuild_size_slider(window, cx);
        cx.notify();
    }

    fn reset_log_view(&mut self) {
        self.last_log_count = self.state.run.as_ref().map_or(0, |r| r.logs.len());
        self.log_copied = false;
        self.log_scroll.scroll_to_bottom();
    }

    fn follow_new_logs(&mut self) {
        let count = self.state.run.as_ref().map_or(0, |r| r.logs.len());
        if count > self.last_log_count {
            self.last_log_count = count;
            self.log_copied = false;
            let max_y = self.log_scroll.max_offset().y;
            let off_y = -self.log_scroll.offset().y;
            if max_y <= px(4.0) || (max_y - off_y) <= px(44.0) {
                self.log_scroll.scroll_to_bottom();
            }
        }
    }

    fn spawn_run_loop(&mut self, cx: &mut Context<Self>) {
        let tick_interval = Duration::from_millis(120);
        self.run_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(tick_interval).await;
                let keep_going = this
                    .update(cx, |app, cx| {
                        let mode = app.state.mode;
                        let cont = app.state.run.as_mut().is_some_and(|run| run.tick(tick_interval, mode));
                        app.follow_new_logs();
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

        let step_header = div()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .pb(px(4.0))
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(
                div()
                    .whitespace_normal()
                    .text_size(px(26.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.ink)
                    .child(step.title()),
            )
            .child(
                div()
                    .whitespace_normal()
                    .text_sm()
                    .text_color(p.ink_2)
                    .child(step.subtitle()),
            );

        let content_area = if step == WizardStep::Progress {
            let body = progress::render_progress(&self.state, &self.log_scroll, self.log_copied, &p, cx);
            div()
                .w_full()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .w_full()
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .max_w(px(972.0))
                        .mx_auto()
                        .px(px(28.0))
                        .py(px(20.0))
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(step_header)
                        .child(body),
                )
                .into_any_element()
        } else {
            let body = match step {
                WizardStep::Model => console::render_model_step(&self.state, &p, cx).into_any_element(),
                WizardStep::Hardmod => console::render_hardmod_step(&self.state, &p, cx).into_any_element(),
                WizardStep::Card => card::render_card_picker(&self.state, &p, cx).into_any_element(),
                WizardStep::Setup => setup::render_setup(&self.state, &p, cx).into_any_element(),
                WizardStep::Size => size::render_size_config(&self.state, &self.size_slider, &p, cx).into_any_element(),
                WizardStep::Confirm => {
                    confirm::render_confirm(&self.state, &self.confirm_input, &p, cx).into_any_element()
                }
                WizardStep::Progress => unreachable!(),
            };
            div()
                .w_full()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .overflow_y_scrollbar()
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .max_w(px(972.0))
                        .mx_auto()
                        .px(px(28.0))
                        .py(px(20.0))
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(step_header)
                        .child(body),
                )
                .into_any_element()
        };

        let main_pane = div()
            .flex_1()
            .h_full()
            .min_w_0()
            .flex()
            .flex_col()
            .child(content_area)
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

fn check_host_space(cache_dir: &std::path::Path) -> Option<u64> {
    #[cfg(feature = "mock")]
    {
        let _ = cache_dir;
        None
    }
    #[cfg(not(feature = "mock"))]
    {
        probe_host_space(cache_dir)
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

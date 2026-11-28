// SPDX-License-Identifier: GPL-3.0-or-later
pub mod mock;
pub mod theme;
mod views;

use gpui::{AppContext, Bounds, WindowBounds, px, size};
use gpui_kit::component::TitleBar;

use crate::views::InstallerApp;
use gpui_kit::assets::Assets;

pub fn run_demo() {
    gpui_kit::application().with_assets(Assets).run(|cx| {
        gpui_kit::init(cx);
        let mut options = TitleBar::window_options();
        options.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1020.0), px(700.0)),
            cx,
        )));
        options.window_min_size = Some(size(px(860.0), px(600.0)));

        gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| InstallerApp::new(window, cx)))
            .expect("open installer window");
        cx.activate(true);
    });
}

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod components;
mod home;
mod registry;
mod shell;
mod theme;
mod tools;

use gpui_kit::TaskExt as _;
use gpui_kit::component::theme::{Theme, ThemeMode};
use gpui_kit::{
    App, AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};

use crate::shell::AppShell;

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx: &mut App| {
            // 初始化 gpui-kit（纯内存，不写本地配置文件）
            gpui_kit::init(cx);
            // 固定清爽浅色主题
            Theme::change(ThemeMode::Light, None, cx);

            let window_bounds = Bounds::centered(None, size(px(1100.0), px(740.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(window_bounds)),
                window_min_size: Some(size(px(860.0), px(580.0))),
                titlebar: Some(TitlebarOptions {
                    title: Some("口袋工具箱".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };

            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| AppShell::new(window, cx))
            })
            .detach_and_log_err(cx);

            cx.activate(true);
        });
}

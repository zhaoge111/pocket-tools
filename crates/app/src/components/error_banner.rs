//! 统一错误与成功提示横幅组件。

use gpui_kit::{IntoElement, ParentElement as _, SharedString, Styled as _, div, px};

use crate::theme;

pub fn error_banner(message: impl Into<SharedString>) -> impl IntoElement {
    div()
        .w_full()
        .px(px(14.0))
        .py(px(10.0))
        .rounded(px(8.0))
        .bg(theme::error_bg())
        .border_1()
        .border_color(theme::error_border())
        .text_sm()
        .text_color(theme::error_text())
        .child(message.into())
}

pub fn info_banner(message: impl Into<SharedString>) -> impl IntoElement {
    div()
        .w_full()
        .px(px(14.0))
        .py(px(10.0))
        .rounded(px(8.0))
        .bg(theme::success_bg())
        .border_1()
        .border_color(theme::success_border())
        .text_sm()
        .text_color(theme::success_text())
        .child(message.into())
}

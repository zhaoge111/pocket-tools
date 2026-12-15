//! 统一白底圆角分组卡片容器。

use gpui_kit::{Div, FontWeight, ParentElement as _, SharedString, Styled as _, div, px};

use crate::theme;

pub fn section_card(title: impl Into<SharedString>) -> Div {
    div()
        .w_full()
        .p(px(18.0))
        .bg(theme::bg_surface())
        .border_1()
        .border_color(theme::border_default())
        .rounded(px(10.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::text_primary())
                .child(title.into()),
        )
}

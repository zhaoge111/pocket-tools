//! 统一结果行组件（标签 + 等宽结果文本 + 一键复制按钮）。

use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::{ClipboardItem, ElementId, IntoElement, ParentElement as _, SharedString, Styled as _, div, px};

use crate::theme;

pub fn result_row(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
) -> impl IntoElement {
    let val_str: SharedString = value.into();
    let copy_val = val_str.to_string();

    div()
        .w_full()
        .px(px(12.0))
        .py(px(7.0))
        .rounded(px(8.0))
        .bg(theme::bg_subtle())
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .text_sm()
                .text_color(theme::text_secondary())
                .child(label.into()),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .font_family(theme::mono_font_family())
                        .text_sm()
                        .text_color(theme::text_primary())
                        .child(val_str),
                )
                .child(
                    Button::new(id)
                        .ghost()
                        .xsmall()
                        .label("复制")
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy_val.clone()));
                        }),
                ),
        )
}

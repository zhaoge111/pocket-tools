//! 统一结果行组件（标签 + 等宽结果文本 + 固定右侧一键复制按钮，支持超长哈希自动分行不挤出按钮）。

use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::{
    ClipboardItem, ElementId, IntoElement, ParentElement as _, SharedString, Styled as _, div, px,
};

use crate::theme;

pub fn result_row(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
) -> impl IntoElement {
    let val_str: SharedString = value.into();
    let copy_val = val_str.to_string();

    // 对于超长无空格十六进制字符串（如 128 位 SHA-512），视觉上拆成每 64 字符一行清晰展示，
    // 点击「复制」仍然复制完整无换行的原始值，确保右侧复制按钮绝不被挤出窗口。
    let display_lines: Vec<String> =
        if copy_val.is_ascii() && copy_val.len() > 80 && !copy_val.contains(' ') {
            copy_val
                .as_bytes()
                .chunks(64)
                .map(|c| std::str::from_utf8(c).unwrap_or_default().to_string())
                .collect()
        } else {
            vec![copy_val.clone()]
        };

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
                .flex_shrink_0()
                .text_sm()
                .text_color(theme::text_secondary())
                .child(label.into()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(10.0))
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .items_end()
                        .font_family(theme::mono_font_family())
                        .text_sm()
                        .text_color(theme::text_primary())
                        .children(display_lines.into_iter().map(|line| div().child(line))),
                )
                .child(
                    div().flex_shrink_0().child(
                        Button::new(id)
                            .ghost()
                            .xsmall()
                            .label("复制")
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy_val.clone()));
                            }),
                    ),
                ),
        )
}

//! 首页工具卡片网格视图。

use std::rc::Rc;

use gpui_kit::{
    App, Context, CursorStyle, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div, px, rgb,
};

use crate::{
    registry::{ALL_TOOLS, ToolId, ToolMeta},
    theme,
};

type OnSelectTool = Rc<dyn Fn(ToolId, &mut Window, &mut App)>;

pub struct HomeView {
    on_select: OnSelectTool,
}

impl HomeView {
    pub fn new(on_select: impl Fn(ToolId, &mut Window, &mut App) + 'static) -> Self {
        Self {
            on_select: Rc::new(on_select),
        }
    }

    fn render_tool_card(&self, meta: &'static ToolMeta) -> impl IntoElement {
        let on_select = self.on_select.clone();
        let tool_id = meta.id;

        div()
            .id(("tool-card", tool_id as usize))
            .w(px(320.0))
            .min_h(px(158.0))
            .p(px(20.0))
            .bg(theme::bg_surface())
            .border_1()
            .border_color(theme::border_default())
            .rounded(px(12.0))
            .cursor(CursorStyle::PointingHand)
            .hover(|style| style.border_color(theme::border_hover()))
            .on_click(move |_, window, cx| {
                (on_select)(tool_id, window, cx);
            })
            .flex()
            .flex_col()
            .justify_between()
            .gap(px(14.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .w(px(38.0))
                                    .h(px(38.0))
                                    .rounded(px(10.0))
                                    .bg(rgb(meta.accent_bg_hex))
                                    .text_color(rgb(meta.accent_fg_hex))
                                    .font_family(theme::mono_font_family())
                                    .font_weight(FontWeight::BOLD)
                                    .text_sm()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(meta.badge_text),
                            )
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::text_primary())
                                    .child(meta.name),
                            ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme::text_secondary())
                            .child(meta.summary),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .children(meta.tags.iter().map(|tag| {
                        div()
                            .px(px(8.0))
                            .py(px(2.0))
                            .rounded(px(6.0))
                            .bg(theme::bg_subtle())
                            .text_xs()
                            .text_color(theme::text_secondary())
                            .child(*tag)
                    })),
            )
    }
}

impl Render for HomeView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .p(px(28.0))
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(
                div()
                    .text_sm()
                    .text_color(theme::text_secondary())
                    .child("选择一个工具开始使用（不监听剪贴板，关闭窗口即释放全部内存）"),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(16.0))
                    .children(ALL_TOOLS.iter().map(|meta| self.render_tool_card(meta))),
            )
    }
}

//! 应用顶层壳视图（无侧边栏路由：`Home` <-> 全屏 `Tool(ToolId)`）。

use std::collections::HashMap;

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::{
    AnyView, AppContext as _, Context, FontWeight, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Render, Styled as _, Window, div, px,
};

use crate::{
    home::HomeView,
    registry::{ALL_TOOLS, ToolId, create_tool_view, find_tool_meta},
    theme,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Home,
    Tool(ToolId),
}

pub struct AppShell {
    route: Route,
    home_view: gpui_kit::Entity<HomeView>,
    /// 纯内存运行期缓存：切回首页再进入保留当前会话输入，退出应用后全部释放。
    cached_views: HashMap<ToolId, AnyView>,
}

impl AppShell {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let shell_entity = cx.entity().downgrade();
        let home_view = cx.new(|_| {
            HomeView::new(move |tool_id, window, cx| {
                if let Some(shell) = shell_entity.upgrade() {
                    shell.update(cx, |this, cx| {
                        this.open_tool(tool_id, window, cx);
                    });
                }
            })
        });

        Self {
            route: Route::Home,
            home_view,
            cached_views: HashMap::new(),
        }
    }

    pub fn open_tool(&mut self, id: ToolId, window: &mut Window, cx: &mut Context<Self>) {
        self.cached_views
            .entry(id)
            .or_insert_with(|| create_tool_view(id, window, cx));
        self.route = Route::Tool(id);
        cx.notify();
    }

    pub fn go_home(&mut self, cx: &mut Context<Self>) {
        self.route = Route::Home;
        cx.notify();
    }

    fn render_top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let header = div()
            .h(px(56.0))
            .w_full()
            .px(px(24.0))
            .bg(theme::bg_surface())
            .border_b_1()
            .border_color(theme::border_default())
            .flex()
            .items_center()
            .justify_between();

        match self.route {
            Route::Home => header
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text_primary())
                                .child("口袋工具箱"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme::text_muted())
                                .child("纯离线 · 零配置"),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme::text_secondary())
                        .child(format!("共 {} 个工具", ALL_TOOLS.len())),
                ),
            Route::Tool(id) => {
                let meta = find_tool_meta(id);
                header
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(14.0))
                            .child(
                                Button::new("back-home")
                                    .ghost()
                                    .label("← 返回首页")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.go_home(cx);
                                    })),
                            )
                            .child(div().w(px(1.0)).h(px(18.0)).bg(theme::border_default()))
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::text_primary())
                                    .child(meta.name),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme::text_muted())
                                    .child(meta.summary),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::text_muted())
                            .child("Esc 返回首页"),
                    )
            }
        }
    }
}

impl Render for AppShell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content: AnyView = match self.route {
            Route::Home => self.home_view.clone().into(),
            Route::Tool(id) => self
                .cached_views
                .get(&id)
                .cloned()
                .unwrap_or_else(|| self.home_view.clone().into()),
        };

        div()
            .size_full()
            .bg(theme::bg_canvas())
            .font_family(theme::ui_font_family())
            .text_color(theme::text_primary())
            .flex()
            .flex_col()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && this.route != Route::Home {
                    this.go_home(cx);
                }
            }))
            .child(self.render_top_bar(cx))
            .child(div().flex_1().min_h_0().w_full().child(content))
    }
}

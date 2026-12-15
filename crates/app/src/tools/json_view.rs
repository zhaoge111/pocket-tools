//! JSON 格式化、压缩、校验、转义、Key 排序、可折叠树形视图与 JSONPath 过滤。

use std::collections::HashSet;

use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::{
    AppContext as _, ClipboardItem, Context, CursorStyle, Entity, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px, rgb,
};
use tools_core::json_tool::{
    FlatJsonNode, FormatOptions, IndentStyle, JsonNodeKind, build_flat_tree,
    collect_all_container_paths, escape_json_string, format_json, minify_json, query_json,
    unescape_json_string,
};

use crate::{
    components::error_banner::{error_banner, info_banner},
    theme,
};

const INDENTS: &[IndentStyle] = &[IndentStyle::Spaces2, IndentStyle::Spaces4, IndentStyle::Tab];

const SAMPLE_JSON: &str = r#"{
  "app": "口袋工具箱",
  "offline": true,
  "version": 1,
  "tools": [
    { "id": "subnet", "name": "子网掩码换算" },
    { "id": "json", "name": "JSON 格式化" }
  ]
}"#;

pub struct JsonView {
    input_state: Entity<TextareaState>,
    output_state: Entity<TextareaState>,
    filter_input: Entity<InputState>,

    indent_index: usize,
    sort_keys: bool,
    /// 0 = 文本视图, 1 = 树形视图
    view_mode: usize,

    expanded_paths: HashSet<String>,
    tree_nodes: Vec<FlatJsonNode>,
    jsonpath_preview: Option<String>,
    error: Option<String>,
    notice: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl JsonView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input_state = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("在此粘贴或输入 JSON 文本...")
                .default_value(SAMPLE_JSON)
        });
        let output_state = cx.new(|cx| {
            TextareaState::new(window, cx).placeholder("格式化 / 压缩 / 查询结果将显示在此处")
        });
        let filter_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("输入关键词过滤树节点，或以 $ 开头执行 JSONPath（如 $.tools[*].name）")
        });

        let sub_in = cx.subscribe_in(&input_state, window, |this, _, ev, window, cx| {
            if matches!(ev, InputEvent::Change) {
                this.refresh_tree_only(cx);
                let _ = window;
            }
        });
        let sub_filter = cx.subscribe_in(&filter_input, window, |this, _, ev, window, cx| {
            if matches!(ev, InputEvent::Change | InputEvent::PressEnter { .. }) {
                this.apply_filter(window, cx);
            }
        });

        let mut expanded = HashSet::new();
        expanded.insert("$".to_string());
        expanded.insert("$.tools".to_string());

        let mut view = Self {
            input_state,
            output_state,
            filter_input,
            indent_index: 0,
            sort_keys: false,
            view_mode: 0,
            expanded_paths: expanded,
            tree_nodes: Vec::new(),
            jsonpath_preview: None,
            error: None,
            notice: None,
            _subscriptions: vec![sub_in, sub_filter],
        };
        view.run_format(window, cx);
        view
    }

    fn options(&self) -> FormatOptions {
        FormatOptions {
            indent: INDENTS[self.indent_index],
            sort_keys: self.sort_keys,
        }
    }

    fn set_output(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.output_state
            .update(cx, |st, cx| st.set_value(text, window, cx));
    }

    fn run_format(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.notice = None;
        self.jsonpath_preview = None;
        let raw = self.input_state.read(cx).value().to_string();
        match format_json(&raw, self.options()) {
            Ok(out) => {
                self.error = None;
                self.set_output(out, window, cx);
                self.refresh_tree_only(cx);
            }
            Err(err) => {
                self.error = Some(err.to_string());
            }
        }
        cx.notify();
    }

    fn run_minify(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.notice = None;
        let raw = self.input_state.read(cx).value().to_string();
        match minify_json(&raw, self.sort_keys) {
            Ok(out) => {
                self.error = None;
                self.set_output(out, window, cx);
            }
            Err(err) => {
                self.error = Some(err.to_string());
            }
        }
        cx.notify();
    }

    fn run_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.notice = None;
        self.error = None;
        let raw = self.input_state.read(cx).value().to_string();
        let out = escape_json_string(&raw);
        self.set_output(out, window, cx);
        cx.notify();
    }

    fn run_unescape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.notice = None;
        let raw = self.input_state.read(cx).value().to_string();
        match unescape_json_string(&raw) {
            Ok(out) => {
                self.error = None;
                self.set_output(out, window, cx);
            }
            Err(err) => {
                self.error = Some(err.to_string());
            }
        }
        cx.notify();
    }

    fn apply_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.notice = None;
        let raw = self.input_state.read(cx).value().to_string();
        let q = self.filter_input.read(cx).value().trim().to_string();

        if q.starts_with('$') {
            match query_json(&raw, &q) {
                Ok(out) => {
                    self.error = None;
                    self.jsonpath_preview = Some(out.clone());
                    self.set_output(out, window, cx);
                }
                Err(err) => {
                    self.jsonpath_preview = None;
                    self.error = Some(err.to_string());
                }
            }
            cx.notify();
            return;
        }

        self.jsonpath_preview = None;
        self.refresh_tree_only(cx);
        cx.notify();
    }

    fn refresh_tree_only(&mut self, cx: &mut Context<Self>) {
        let raw = self.input_state.read(cx).value().to_string();
        if raw.trim().is_empty() {
            self.tree_nodes.clear();
            self.error = None;
            return;
        }
        let q = self.filter_input.read(cx).value().trim().to_string();
        let kw = (!q.is_empty() && !q.starts_with('$')).then_some(q.as_str());
        match build_flat_tree(&raw, &self.expanded_paths, kw) {
            Ok(nodes) => {
                self.tree_nodes = nodes;
                self.error = None;
            }
            Err(err) => {
                self.tree_nodes.clear();
                self.error = Some(err.to_string());
            }
        }
    }

    fn expand_all(&mut self, cx: &mut Context<Self>) {
        let raw = self.input_state.read(cx).value().to_string();
        if let Ok(paths) = collect_all_container_paths(&raw) {
            self.expanded_paths = paths;
            self.refresh_tree_only(cx);
            cx.notify();
        }
    }

    fn collapse_all(&mut self, cx: &mut Context<Self>) {
        self.expanded_paths.clear();
        self.expanded_paths.insert("$".to_string());
        self.refresh_tree_only(cx);
        cx.notify();
    }

    fn toggle_node(&mut self, path: &str, cx: &mut Context<Self>) {
        if self.expanded_paths.contains(path) {
            self.expanded_paths.remove(path);
        } else {
            self.expanded_paths.insert(path.to_string());
        }
        self.refresh_tree_only(cx);
        cx.notify();
    }

    fn render_tree_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut container = div()
            .size_full()
            .bg(theme::bg_surface())
            .border_1()
            .border_color(theme::border_default())
            .rounded(px(10.0))
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().flex_1().child(Input::new(&self.filter_input)))
                    .child(
                        Button::new("json-expand-all")
                            .outline()
                            .small()
                            .label("全部展开")
                            .on_click(cx.listener(|this, _, _, cx| this.expand_all(cx))),
                    )
                    .child(
                        Button::new("json-collapse-all")
                            .outline()
                            .small()
                            .label("全部折叠")
                            .on_click(cx.listener(|this, _, _, cx| this.collapse_all(cx))),
                    ),
            );

        if let Some(jp) = &self.jsonpath_preview {
            let copy_jp = jp.clone();
            container = container.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .p(px(12.0))
                    .rounded(px(8.0))
                    .bg(theme::bg_subtle())
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::accent_primary())
                                    .child("JSONPath 查询结果"),
                            )
                            .child(
                                Button::new("copy-jp-res")
                                    .ghost()
                                    .xsmall()
                                    .label("复制结果")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copy_jp.clone(),
                                        ));
                                        this.notice = Some("已复制 JSONPath 查询结果".into());
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .id("jp-scroll")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .font_family(theme::mono_font_family())
                            .text_xs()
                            .text_color(theme::text_primary())
                            .child(jp.clone()),
                    ),
            );
            return container;
        }

        container.child(
            div()
                .id("json-tree-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .children(self.tree_nodes.iter().enumerate().map(|(idx, node)| {
                    let indent_px = (node.depth as f32) * 18.0;
                    let toggle_path = node.path.clone();
                    let copy_path = node.path.clone();
                    let expandable = node.expandable;
                    let caret = if !expandable {
                        "  "
                    } else if node.expanded {
                        "▾ "
                    } else {
                        "▸ "
                    };

                    let val_color = match node.kind {
                        JsonNodeKind::String => rgb(0x15803D),
                        JsonNodeKind::Number => rgb(0x1D4ED8),
                        JsonNodeKind::Bool => rgb(0xB45309),
                        JsonNodeKind::Null => rgb(0x94A3B8),
                        JsonNodeKind::Object { .. } | JsonNodeKind::Array { .. } => rgb(0x475569),
                    };

                    let mut row = div()
                        .id(("json-tree-row", idx))
                        .w_full()
                        .pl(px(8.0 + indent_px))
                        .pr(px(8.0))
                        .py(px(4.0))
                        .rounded(px(6.0))
                        .hover(|s| s.bg(theme::bg_subtle()))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0));

                    if expandable {
                        row = row
                            .cursor(CursorStyle::PointingHand)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_node(&toggle_path, cx);
                            }));
                    }

                    let mut left = div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .font_family(theme::mono_font_family())
                        .text_xs()
                        .child(div().text_color(theme::text_muted()).child(caret));

                    if let Some(k) = &node.key {
                        left = left
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0x0F172A))
                                    .child(k.clone()),
                            )
                            .child(div().text_color(theme::text_muted()).child(": "));
                    } else {
                        left = left.child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::accent_primary())
                                .child("$ "),
                        );
                    }

                    left = left.child(div().text_color(val_color).child(node.preview.clone()));

                    row.child(left).child(
                        Button::new(("copy-node-path", idx))
                            .ghost()
                            .xsmall()
                            .label("路径")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy_path.clone()));
                                this.notice = Some(format!("已复制节点路径：{copy_path}"));
                                cx.notify();
                            })),
                    )
                })),
        )
    }
}

impl Render for JsonView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let raw_text = self.input_state.read(cx).value().to_string();
        let byte_len = raw_text.len();
        let line_count = raw_text.lines().count().max(1);

        let toolbar = div()
            .w_full()
            .p(px(12.0))
            .bg(theme::bg_surface())
            .border_1()
            .border_color(theme::border_default())
            .rounded(px(10.0))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        Button::new("json-fmt")
                            .primary()
                            .small()
                            .label("格式化")
                            .on_click(cx.listener(|this, _, w, cx| this.run_format(w, cx))),
                    )
                    .child(
                        Button::new("json-min")
                            .outline()
                            .small()
                            .label("压缩")
                            .on_click(cx.listener(|this, _, w, cx| this.run_minify(w, cx))),
                    )
                    .child(
                        Button::new("json-esc")
                            .outline()
                            .small()
                            .label("转义")
                            .on_click(cx.listener(|this, _, w, cx| this.run_escape(w, cx))),
                    )
                    .child(
                        Button::new("json-unesc")
                            .outline()
                            .small()
                            .label("去转义")
                            .on_click(cx.listener(|this, _, w, cx| this.run_unescape(w, cx))),
                    )
                    .child(
                        TabBar::new("json-indent")
                            .segmented()
                            .selected_index(self.indent_index)
                            .on_click(cx.listener(|this, idx: &usize, w, cx| {
                                this.indent_index = *idx;
                                this.run_format(w, cx);
                            }))
                            .child(Tab::new().label("2 空格"))
                            .child(Tab::new().label("4 空格"))
                            .child(Tab::new().label("Tab")),
                    )
                    .child(
                        Switch::new("json-sort-keys")
                            .label("Key 排序")
                            .checked(self.sort_keys)
                            .on_change(cx.listener(|this, checked: &bool, w, cx| {
                                this.sort_keys = *checked;
                                this.run_format(w, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        TabBar::new("json-view-mode")
                            .segmented()
                            .selected_index(self.view_mode)
                            .on_click(cx.listener(|this, idx: &usize, _, cx| {
                                this.view_mode = *idx;
                                if this.view_mode == 1 {
                                    this.refresh_tree_only(cx);
                                }
                                cx.notify();
                            }))
                            .child(Tab::new().label("文本视图"))
                            .child(Tab::new().label("树形视图")),
                    )
                    .child(
                        Button::new("json-copy")
                            .outline()
                            .small()
                            .label("复制结果")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let out = this.output_state.read(cx).value().to_string();
                                if !out.is_empty() {
                                    cx.write_to_clipboard(ClipboardItem::new_string(out));
                                    this.notice = Some("已复制输出区内容".into());
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        Button::new("json-clear")
                            .ghost()
                            .small()
                            .label("清空")
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.input_state.update(cx, |s, cx| s.set_value("", w, cx));
                                this.output_state.update(cx, |s, cx| s.set_value("", w, cx));
                                this.tree_nodes.clear();
                                this.error = None;
                                this.notice = None;
                                cx.notify();
                            })),
                    ),
            );

        let left_pane = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(theme::bg_surface())
            .border_1()
            .border_color(theme::border_default())
            .rounded(px(10.0))
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text_secondary())
                            .child("原始 JSON 输入"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::text_muted())
                            .child(format!("{line_count} 行 · {byte_len} 字节")),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .font_family(theme::mono_font_family())
                    .child(Textarea::new(&self.input_state).h(px(470.0))),
            );

        let right_pane = if self.view_mode == 0 {
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .bg(theme::bg_surface())
                .border_1()
                .border_color(theme::border_default())
                .rounded(px(10.0))
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text_secondary())
                                .child("输出结果"),
                        )
                        .child(div().flex_1().child(Input::new(&self.filter_input))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .font_family(theme::mono_font_family())
                        .child(Textarea::new(&self.output_state).h(px(470.0)).readonly(true)),
                )
        } else {
            div().flex_1().min_w_0().h_full().child(self.render_tree_panel(cx))
        };

        let mut root = div()
            .size_full()
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(toolbar);

        if let Some(err) = &self.error {
            root = root.child(error_banner(err.clone()));
        } else if let Some(msg) = &self.notice {
            root = root.child(info_banner(msg.clone()));
        }

        root.child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .gap(px(14.0))
                .child(left_pane)
                .child(right_pane),
        )
    }
}

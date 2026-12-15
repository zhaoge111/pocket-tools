//! 随机密码生成视图（极简固定规则：仅保留数量 n、长度 x、生成、逐行复制与复制全部）。

use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    div, px,
};
use tools_core::password::{MAX_BATCH_COUNT, MAX_PASSWORD_LEN, MIN_PASSWORD_LEN, generate_passwords};

use crate::{
    components::{
        error_banner::{error_banner, info_banner},
        section_card::section_card,
    },
    theme,
};

pub struct PasswordView {
    count_input: Entity<InputState>,
    length_input: Entity<InputState>,
    passwords: Vec<String>,
    error: Option<String>,
    notice: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl PasswordView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let count_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("数量 n")
                .default_value("10")
        });
        let length_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("长度 x (≥6)")
                .default_value("16")
        });

        let sub1 = cx.subscribe_in(&count_input, window, |this, _, event, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.generate(cx);
            }
        });
        let sub2 = cx.subscribe_in(&length_input, window, |this, _, event, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.generate(cx);
            }
        });

        let mut view = Self {
            count_input,
            length_input,
            passwords: Vec::new(),
            error: None,
            notice: None,
            _subscriptions: vec![sub1, sub2],
        };
        view.generate(cx);
        view
    }

    fn generate(&mut self, cx: &mut Context<Self>) {
        self.notice = None;
        let count_str = self.count_input.read(cx).value().trim().to_string();
        let len_str = self.length_input.read(cx).value().trim().to_string();

        let count: usize = match count_str.parse() {
            Ok(v) => v,
            Err(_) => {
                self.error = Some(format!(
                    "生成数量 n 必须为 1..={MAX_BATCH_COUNT} 之间的正整数"
                ));
                self.passwords.clear();
                cx.notify();
                return;
            }
        };

        let length: usize = match len_str.parse() {
            Ok(v) => v,
            Err(_) => {
                self.error = Some(format!(
                    "密码长度 x 必须为 {MIN_PASSWORD_LEN}..={MAX_PASSWORD_LEN} 之间的整数"
                ));
                self.passwords.clear();
                cx.notify();
                return;
            }
        };

        match generate_passwords(count, length) {
            Ok(list) => {
                self.passwords = list;
                self.error = None;
            }
            Err(err) => {
                self.passwords.clear();
                self.error = Some(err.to_string());
            }
        }
        cx.notify();
    }

    fn copy_all(&mut self, cx: &mut Context<Self>) {
        if self.passwords.is_empty() {
            return;
        }
        let joined = self.passwords.join("\n");
        cx.write_to_clipboard(ClipboardItem::new_string(joined));
        self.notice = Some(format!("已复制全部 {} 个密码（每行一个，无序号）", self.passwords.len()));
        cx.notify();
    }
}

impl Render for PasswordView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = div()
            .size_full()
            .p(px(24.0))
            .flex()
            .flex_col()
            .gap(px(16.0));

        // 顶部精简控制栏
        root = root.child(
            section_card("生成参数").child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(14.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme::text_secondary())
                                    .child("数量 n"),
                            )
                            .child(div().w(px(110.0)).child(Input::new(&self.count_input))),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme::text_secondary())
                                    .child("长度 x"),
                            )
                            .child(div().w(px(110.0)).child(Input::new(&self.length_input))),
                    )
                    .child(
                        Button::new("pwd-generate")
                            .primary()
                            .label("生成密码")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.generate(cx);
                            })),
                    )
                    .child(
                        Button::new("pwd-copy-all")
                            .outline()
                            .label("复制全部")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.copy_all(cx);
                            })),
                    ),
            ),
        );

        if let Some(err) = &self.error {
            root = root.child(error_banner(err.clone()));
        }
        if let Some(msg) = &self.notice {
            root = root.child(info_banner(msg.clone()));
        }

        // 密码列表卡片（可滚动）
        let list_card = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .p(px(18.0))
            .bg(theme::bg_surface())
            .border_1()
            .border_color(theme::border_default())
            .rounded(px(10.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(theme::text_primary())
                            .child(format!("生成结果（{} 个）", self.passwords.len())),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::text_muted())
                            .child("规则：首尾为字母 · 中间至少含大写/小写/数字/下划线 · 已排除 0 O o 1 I l · 系统加密随机源"),
                    ),
            )
            .child(
                div()
                    .id("pwd-list-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .children(self.passwords.iter().enumerate().map(|(idx, pwd)| {
                        let pwd_text = pwd.clone();
                        let copy_text = pwd.clone();
                        div()
                            .w_full()
                            .px(px(12.0))
                            .py(px(7.0))
                            .rounded(px(8.0))
                            .bg(theme::bg_subtle())
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .font_family(theme::mono_font_family())
                                    .text_sm()
                                    .text_color(theme::text_primary())
                                    .child(pwd_text),
                            )
                            .child(
                                Button::new(("pwd-copy-row", idx))
                                    .ghost()
                                    .xsmall()
                                    .label("复制")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copy_text.clone(),
                                        ));
                                        this.notice = Some(format!("已复制第 {} 行密码", idx + 1));
                                        cx.notify();
                                    })),
                            )
                    })),
            );

        root.child(list_card)
    }
}

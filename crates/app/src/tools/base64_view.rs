//! Base64 文本编解码（Standard / URL-Safe / Padding）与本地文件/图片 Data URI 互转。

use std::path::PathBuf;

use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, ExternalPaths, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use tools_core::base64_tool::{
    Base64Alphabet, Base64Options, DecodedBinary, EncodedBinary, decode_bytes, decode_text,
    encode_bytes, encode_text,
};

use crate::{
    components::{
        error_banner::{error_banner, info_banner},
        result_row::result_row,
        section_card::section_card,
    },
    theme,
};

const PREVIEW_CHAR_LIMIT: usize = 4096;

pub struct Base64View {
    /// 0 = 文本编解码, 1 = 文件/图片编解码
    mode_tab: usize,
    url_safe: bool,
    padding: bool,
    ignore_whitespace: bool,

    // 文本模式
    plain_input: Entity<TextareaState>,
    encoded_input: Entity<TextareaState>,
    text_error: Option<String>,
    text_notice: Option<String>,

    // 文件模式 - 编码
    source_file_name: Option<String>,
    encoded_binary: Option<EncodedBinary>,
    as_data_uri: bool,
    file_encode_error: Option<String>,
    file_encode_notice: Option<String>,

    // 文件模式 - 解码
    binary_b64_input: Entity<TextareaState>,
    decoded_binary: Option<DecodedBinary>,
    file_decode_error: Option<String>,
    file_decode_notice: Option<String>,
}

impl Base64View {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let plain_input = cx.new(|cx| {
            TextareaState::new(window, cx).placeholder("在此输入需要编码的 UTF-8 明文...")
        });
        let encoded_input = cx.new(|cx| {
            TextareaState::new(window, cx).placeholder("在此粘贴需要解码的 Base64 字符串...")
        });
        let binary_b64_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("粘贴纯 Base64 或 data:image/png;base64,... 字符串，解析后可保存为本地文件")
        });

        Self {
            mode_tab: 0,
            url_safe: false,
            padding: true,
            ignore_whitespace: true,
            plain_input,
            encoded_input,
            text_error: None,
            text_notice: None,
            source_file_name: None,
            encoded_binary: None,
            as_data_uri: true,
            file_encode_error: None,
            file_encode_notice: None,
            binary_b64_input,
            decoded_binary: None,
            file_decode_error: None,
            file_decode_notice: None,
        }
    }

    fn options(&self) -> Base64Options {
        Base64Options {
            alphabet: if self.url_safe {
                Base64Alphabet::UrlSafe
            } else {
                Base64Alphabet::Standard
            },
            padding: self.padding,
            ignore_whitespace: self.ignore_whitespace,
        }
    }

    fn run_text_encode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.text_error = None;
        self.text_notice = None;
        let plain = self.plain_input.read(cx).value().to_string();
        let out = encode_text(&plain, self.options());
        self.encoded_input
            .update(cx, |s, cx| s.set_value(out, window, cx));
        cx.notify();
    }

    fn run_text_decode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.text_notice = None;
        let raw = self.encoded_input.read(cx).value().to_string();
        match decode_text(&raw, self.options()) {
            Ok(plain) => {
                self.text_error = None;
                self.plain_input
                    .update(cx, |s, cx| s.set_value(plain, window, cx));
            }
            Err(err) => {
                self.text_error = Some(err.to_string());
            }
        }
        cx.notify();
    }

    fn load_file_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.file_encode_notice = None;
        match std::fs::read(&path) {
            Ok(bytes) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.display().to_string());
                self.source_file_name = Some(name);
                self.encoded_binary = Some(encode_bytes(&bytes, self.options()));
                self.file_encode_error = None;
            }
            Err(e) => {
                self.file_encode_error = Some(format!("读取文件失败：{e}"));
            }
        }
        cx.notify();
    }

    fn pick_file_to_encode(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = rfd::FileDialog::new().pick_file() {
            self.load_file_path(path, cx);
        }
    }

    fn parse_binary_base64(&mut self, cx: &mut Context<Self>) {
        self.file_decode_notice = None;
        let raw = self.binary_b64_input.read(cx).value().to_string();
        match decode_bytes(&raw, self.options()) {
            Ok(decoded) => {
                self.decoded_binary = Some(decoded);
                self.file_decode_error = None;
            }
            Err(e) => {
                self.decoded_binary = None;
                self.file_decode_error = Some(e.to_string());
            }
        }
        cx.notify();
    }

    fn save_decoded_file(&mut self, cx: &mut Context<Self>) {
        let Some(decoded) = &self.decoded_binary else {
            return;
        };
        let default_name = format!("decoded.{}", decoded.suggested_extension);
        if let Some(path) = rfd::FileDialog::new().set_file_name(&default_name).save_file() {
            match std::fs::write(&path, &decoded.bytes) {
                Ok(_) => {
                    self.file_decode_error = None;
                    self.file_decode_notice = Some(format!("已保存到 {}", path.display()));
                }
                Err(e) => {
                    self.file_decode_error = Some(format!("写入文件失败：{e}"));
                }
            }
            cx.notify();
        }
    }

    fn render_options_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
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
            .gap(px(12.0))
            .child(
                TabBar::new("b64-mode-tabs")
                    .segmented()
                    .selected_index(self.mode_tab)
                    .on_click(cx.listener(|this, idx: &usize, _, cx| {
                        this.mode_tab = *idx;
                        cx.notify();
                    }))
                    .child(Tab::new().label("文本编解码"))
                    .child(Tab::new().label("文件 / 图片编解码")),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(14.0))
                    .child(
                        TabBar::new("b64-alphabet")
                            .segmented()
                            .selected_index(if self.url_safe { 1 } else { 0 })
                            .on_click(cx.listener(|this, idx: &usize, _, cx| {
                                this.url_safe = *idx == 1;
                                cx.notify();
                            }))
                            .child(Tab::new().label("Standard (+/)"))
                            .child(Tab::new().label("URL-Safe (-_)")),
                    )
                    .child(
                        Switch::new("b64-padding")
                            .label("包含 = 填充")
                            .checked(self.padding)
                            .on_change(cx.listener(|this, v: &bool, _, cx| {
                                this.padding = *v;
                                cx.notify();
                            })),
                    )
                    .child(
                        Switch::new("b64-ignore-ws")
                            .label("解码忽略空白")
                            .checked(self.ignore_whitespace)
                            .on_change(cx.listener(|this, v: &bool, _, cx| {
                                this.ignore_whitespace = *v;
                                cx.notify();
                            })),
                    ),
            )
    }

    fn render_text_mode(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut wrap = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.0));

        if let Some(err) = &self.text_error {
            wrap = wrap.child(error_banner(err.clone()));
        } else if let Some(msg) = &self.text_notice {
            wrap = wrap.child(info_banner(msg.clone()));
        }

        let left = section_card("UTF-8 明文")
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        Button::new("b64-encode-btn")
                            .primary()
                            .small()
                            .label("编码 →")
                            .on_click(cx.listener(|this, _, w, cx| this.run_text_encode(w, cx))),
                    )
                    .child(
                        Button::new("b64-copy-plain")
                            .outline()
                            .small()
                            .label("复制明文")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let v = this.plain_input.read(cx).value().to_string();
                                if !v.is_empty() {
                                    cx.write_to_clipboard(ClipboardItem::new_string(v));
                                    this.text_notice = Some("已复制明文".into());
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        Button::new("b64-clear-all")
                            .ghost()
                            .small()
                            .label("清空两侧")
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.plain_input.update(cx, |s, cx| s.set_value("", w, cx));
                                this.encoded_input.update(cx, |s, cx| s.set_value("", w, cx));
                                this.text_error = None;
                                this.text_notice = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .font_family(theme::mono_font_family())
                    .child(Textarea::new(&self.plain_input).h(px(400.0))),
            );

        let right = section_card("Base64 密文")
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        Button::new("b64-decode-btn")
                            .primary()
                            .small()
                            .label("← 解码")
                            .on_click(cx.listener(|this, _, w, cx| this.run_text_decode(w, cx))),
                    )
                    .child(
                        Button::new("b64-copy-encoded")
                            .outline()
                            .small()
                            .label("复制 Base64")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let v = this.encoded_input.read(cx).value().to_string();
                                if !v.is_empty() {
                                    cx.write_to_clipboard(ClipboardItem::new_string(v));
                                    this.text_notice = Some("已复制 Base64 文本".into());
                                    cx.notify();
                                }
                            })),
                    ),
            )
            .child(
                div()
                    .font_family(theme::mono_font_family())
                    .child(Textarea::new(&self.encoded_input).h(px(400.0))),
            );

        wrap.child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .gap(px(14.0))
                .child(div().flex_1().min_w_0().child(left))
                .child(div().flex_1().min_w_0().child(right)),
        )
    }

    fn render_file_mode(&self, cx: &mut Context<Self>) -> impl IntoElement {
        // 左卡：文件/图片 -> Base64
        let mut left_card = section_card("本地文件 / 图片 → Base64").child(
            div()
                .id("b64-file-dropzone")
                .w_full()
                .p(px(20.0))
                .rounded(px(10.0))
                .bg(theme::bg_subtle())
                .border_1()
                .border_color(theme::border_hover())
                .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                    if let Some(first) = paths.paths().first() {
                        this.load_file_path(first.clone(), cx);
                    }
                }))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .text_sm()
                        .text_color(theme::text_secondary())
                        .child("将本地文件或图片拖拽到此处，或点击下方按钮选择"),
                )
                .child(
                    Button::new("b64-pick-file")
                        .primary()
                        .small()
                        .label("选择本地文件")
                        .on_click(cx.listener(|this, _, _, cx| this.pick_file_to_encode(cx))),
                ),
        );

        if let Some(err) = &self.file_encode_error {
            left_card = left_card.child(error_banner(err.clone()));
        }
        if let Some(msg) = &self.file_encode_notice {
            left_card = left_card.child(info_banner(msg.clone()));
        }

        if let Some(enc) = &self.encoded_binary {
            let full_str = if self.as_data_uri {
                &enc.data_uri
            } else {
                &enc.raw_base64
            };
            let truncated = if full_str.len() > PREVIEW_CHAR_LIMIT {
                format!(
                    "{}\n\n...（完整内容共 {} 字符，界面仅预览前 {} 字符，点击上方复制将写入完整内容）",
                    &full_str[..PREVIEW_CHAR_LIMIT],
                    full_str.len(),
                    PREVIEW_CHAR_LIMIT
                )
            } else {
                full_str.clone()
            };

            left_card = left_card
                .child(result_row(
                    "b64-file-name",
                    "文件名",
                    self.source_file_name.clone().unwrap_or_default(),
                ))
                .child(result_row(
                    "b64-file-meta",
                    "检测 MIME / 原始大小",
                    format!("{} · {} 字节", enc.mime_type, enc.raw_byte_len),
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            TabBar::new("b64-out-fmt")
                                .segmented()
                                .selected_index(if self.as_data_uri { 0 } else { 1 })
                                .on_click(cx.listener(|this, idx: &usize, _, cx| {
                                    this.as_data_uri = *idx == 0;
                                    cx.notify();
                                }))
                                .child(Tab::new().label("Data URI"))
                                .child(Tab::new().label("纯 Base64")),
                        )
                        .child(
                            Button::new("b64-copy-file-out")
                                .outline()
                                .small()
                                .label("复制完整编码")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(e) = &this.encoded_binary {
                                        let content = if this.as_data_uri {
                                            e.data_uri.clone()
                                        } else {
                                            e.raw_base64.clone()
                                        };
                                        let len = content.len();
                                        cx.write_to_clipboard(ClipboardItem::new_string(content));
                                        this.file_encode_notice =
                                            Some(format!("已复制完整编码（共 {len} 字符）"));
                                        cx.notify();
                                    }
                                })),
                        ),
                )
                .child(
                    div()
                        .id("b64-enc-preview")
                        .max_h(px(180.0))
                        .overflow_y_scroll()
                        .p(px(10.0))
                        .rounded(px(8.0))
                        .bg(theme::bg_subtle())
                        .font_family(theme::mono_font_family())
                        .text_xs()
                        .text_color(theme::text_primary())
                        .child(truncated),
                );
        }

        // 右卡：Base64 / Data URI -> 还原文件
        let mut right_card = section_card("Base64 / Data URI → 还原保存为文件")
            .child(
                div()
                    .font_family(theme::mono_font_family())
                    .child(Textarea::new(&self.binary_b64_input).h(px(180.0))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        Button::new("b64-parse-bin")
                            .primary()
                            .small()
                            .label("解析内容")
                            .on_click(cx.listener(|this, _, _, cx| this.parse_binary_base64(cx))),
                    )
                    .child(
                        Button::new("b64-save-bin")
                            .outline()
                            .small()
                            .label("保存为文件")
                            .on_click(cx.listener(|this, _, _, cx| this.save_decoded_file(cx))),
                    ),
            );

        if let Some(err) = &self.file_decode_error {
            right_card = right_card.child(error_banner(err.clone()));
        }
        if let Some(msg) = &self.file_decode_notice {
            right_card = right_card.child(info_banner(msg.clone()));
        }
        if let Some(dec) = &self.decoded_binary {
            right_card = right_card
                .child(result_row("b64-dec-mime", "识别 MIME 类型", dec.mime_type.clone()))
                .child(result_row(
                    "b64-dec-ext",
                    "建议扩展名 / 文件大小",
                    format!(".{} · {} 字节", dec.suggested_extension, dec.bytes.len()),
                ))
                .child(
                    div()
                        .px(px(12.0))
                        .py(px(8.0))
                        .rounded(px(8.0))
                        .bg(theme::accent_soft_bg())
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::accent_primary())
                        .child(if dec.is_previewable_image {
                            "已识别为图片文件，点击「保存为文件」即可导出本地图片"
                        } else {
                            "二进制数据解析成功，点击「保存为文件」即可导出"
                        }),
                );
        }

        div()
            .id("b64-file-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .w_full()
            .flex()
            .gap(px(14.0))
            .child(div().flex_1().min_w_0().child(left_card))
            .child(div().flex_1().min_w_0().child(right_card))
    }
}

impl Render for Base64View {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = div()
            .size_full()
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(self.render_options_bar(cx));

        root = if self.mode_tab == 0 {
            root.child(self.render_text_mode(cx))
        } else {
            root.child(self.render_file_mode(cx))
        };

        root
    }
}

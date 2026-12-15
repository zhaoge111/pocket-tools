//! IPv4 子网掩码换算视图（网段解析 / 主机数反推 / 掩码互转 / 子网划分与汇总）。

use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, px,
};
use tools_core::subnet::{
    MaskInfo, SplitBy, SubnetInfo, SummarizeResult, mask_for_host_capacity, parse_mask,
    parse_subnet_info, split_subnet, summarize_cidrs,
};

use crate::{
    components::{
        error_banner::{error_banner, info_banner},
        result_row::result_row,
        section_card::section_card,
    },
    theme,
};

const MAX_SPLIT_ITEMS: usize = 4096;

pub struct SubnetView {
    active_tab: usize,

    // Tab 0: 网段解析
    info_input: Entity<InputState>,
    info_result: Option<SubnetInfo>,
    info_error: Option<String>,

    // Tab 1: 按主机数反推掩码
    cap_input: Entity<InputState>,
    cap_result: Option<(u64, MaskInfo)>,
    cap_error: Option<String>,

    // Tab 2: 掩码互转
    mask_input: Entity<InputState>,
    mask_result: Option<MaskInfo>,
    mask_error: Option<String>,

    // Tab 3: 子网划分与汇总
    split_parent_input: Entity<InputState>,
    split_by_count: bool,
    split_param_input: Entity<InputState>,
    split_results: Vec<SubnetInfo>,
    split_error: Option<String>,
    split_notice: Option<String>,

    sum_input: Entity<TextareaState>,
    sum_result: Option<SummarizeResult>,
    sum_error: Option<String>,
    sum_notice: Option<String>,

    _subscriptions: Vec<Subscription>,
}

impl SubnetView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let info_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("例如 192.168.1.2/24 或 192.168.1.2 255.255.255.0")
                .default_value("192.168.1.2/24")
        });
        let cap_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("输入所需可用主机数，例如 50")
                .default_value("50")
        });
        let mask_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("输入 CIDR 前缀（如 24）或点分掩码（如 255.255.255.0）")
                .default_value("24")
        });
        let split_parent_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("父网段，如 192.168.1.0/24")
                .default_value("192.168.1.0/24")
        });
        let split_param_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("目标前缀（如 26）或子网数量（如 4）")
                .default_value("26")
        });
        let sum_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("每行一个 CIDR 或 IPv4 地址，例如：\n192.168.1.0/26\n192.168.1.64/26")
                .default_value("192.168.1.0/26\n192.168.1.64/26\n192.168.1.128/26\n192.168.1.192/26")
        });

        let s1 = cx.subscribe_in(&info_input, window, |this, _, ev, _, cx| {
            if matches!(ev, InputEvent::Change | InputEvent::PressEnter { .. }) {
                this.run_info(cx);
            }
        });
        let s2 = cx.subscribe_in(&cap_input, window, |this, _, ev, _, cx| {
            if matches!(ev, InputEvent::Change | InputEvent::PressEnter { .. }) {
                this.run_capacity(cx);
            }
        });
        let s3 = cx.subscribe_in(&mask_input, window, |this, _, ev, _, cx| {
            if matches!(ev, InputEvent::Change | InputEvent::PressEnter { .. }) {
                this.run_mask(cx);
            }
        });

        let mut view = Self {
            active_tab: 0,
            info_input,
            info_result: None,
            info_error: None,
            cap_input,
            cap_result: None,
            cap_error: None,
            mask_input,
            mask_result: None,
            mask_error: None,
            split_parent_input,
            split_by_count: false,
            split_param_input,
            split_results: Vec::new(),
            split_error: None,
            split_notice: None,
            sum_input,
            sum_result: None,
            sum_error: None,
            sum_notice: None,
            _subscriptions: vec![s1, s2, s3],
        };
        view.run_info(cx);
        view.run_capacity(cx);
        view.run_mask(cx);
        view.run_split(cx);
        view.run_summarize(cx);
        view
    }

    fn run_info(&mut self, cx: &mut Context<Self>) {
        let raw = self.info_input.read(cx).value().to_string();
        match parse_subnet_info(&raw) {
            Ok(info) => {
                self.info_result = Some(info);
                self.info_error = None;
            }
            Err(e) => {
                self.info_result = None;
                self.info_error = Some(e.to_string());
            }
        }
        cx.notify();
    }

    fn run_capacity(&mut self, cx: &mut Context<Self>) {
        let raw = self.cap_input.read(cx).value().trim().to_string();
        match raw.parse::<u64>() {
            Ok(n) => match mask_for_host_capacity(n) {
                Ok(m) => {
                    self.cap_result = Some((n, m));
                    self.cap_error = None;
                }
                Err(e) => {
                    self.cap_result = None;
                    self.cap_error = Some(e.to_string());
                }
            },
            Err(_) => {
                self.cap_result = None;
                self.cap_error = Some("请输入正整数主机数量（例如 50）".into());
            }
        }
        cx.notify();
    }

    fn run_mask(&mut self, cx: &mut Context<Self>) {
        let raw = self.mask_input.read(cx).value().to_string();
        match parse_mask(&raw) {
            Ok(m) => {
                self.mask_result = Some(m);
                self.mask_error = None;
            }
            Err(e) => {
                self.mask_result = None;
                self.mask_error = Some(e.to_string());
            }
        }
        cx.notify();
    }

    fn run_split(&mut self, cx: &mut Context<Self>) {
        self.split_notice = None;
        let parent = self.split_parent_input.read(cx).value().to_string();
        let param = self.split_param_input.read(cx).value().trim().to_string();

        let by = if self.split_by_count {
            match param.parse::<u32>() {
                Ok(n) => SplitBy::SubnetCount(n),
                Err(_) => {
                    self.split_results.clear();
                    self.split_error = Some("请输入有效的正整数子网数量（例如 4）".into());
                    cx.notify();
                    return;
                }
            }
        } else {
            let cleaned = param.trim_start_matches('/');
            match cleaned.parse::<u8>() {
                Ok(p) => SplitBy::TargetPrefix(p),
                Err(_) => {
                    self.split_results.clear();
                    self.split_error = Some("请输入有效的目标前缀长度（0..=32，例如 26）".into());
                    cx.notify();
                    return;
                }
            }
        };

        match split_subnet(&parent, by, MAX_SPLIT_ITEMS) {
            Ok(list) => {
                self.split_results = list;
                self.split_error = None;
            }
            Err(e) => {
                self.split_results.clear();
                self.split_error = Some(e.to_string());
            }
        }
        cx.notify();
    }

    fn run_summarize(&mut self, cx: &mut Context<Self>) {
        self.sum_notice = None;
        let raw = self.sum_input.read(cx).value().to_string();
        let lines: Vec<&str> = raw.lines().collect();
        match summarize_cidrs(&lines) {
            Ok(res) => {
                self.sum_result = Some(res);
                self.sum_error = None;
            }
            Err(e) => {
                self.sum_result = None;
                self.sum_error = Some(e.to_string());
            }
        }
        cx.notify();
    }

    fn render_info_tab(&self) -> impl IntoElement {
        let mut card = section_card("网段解析（支持 192.168.1.2/24 或 192.168.1.2 255.255.255.0）")
            .child(Input::new(&self.info_input));

        if let Some(err) = &self.info_error {
            card = card.child(error_banner(err.clone()));
        } else if let Some(info) = &self.info_result {
            let broadcast_str = info
                .broadcast
                .map(|b| b.to_string())
                .unwrap_or_else(|| "无（RFC 3021 特殊网段）".into());

            card = card
                .child(result_row("sub-cidr", "标准网段 (CIDR)", info.cidr_string()))
                .child(result_row("sub-net", "网络地址", info.network.to_string()))
                .child(result_row("sub-bcast", "广播地址", broadcast_str))
                .child(result_row(
                    "sub-range",
                    "可用主机范围",
                    info.usable_range_string(),
                ))
                .child(result_row(
                    "sub-counts",
                    "总地址数 / 可用主机数",
                    format!("{} / {}", info.total_addresses, info.usable_hosts),
                ))
                .child(result_row("sub-mask", "点分十进制掩码", info.mask.to_string()))
                .child(result_row("sub-wild", "反掩码 (Wildcard)", info.wildcard.to_string()))
                .child(result_row(
                    "sub-priv",
                    "地址属性",
                    if info.is_private {
                        "私有内网地址 (RFC 1918)"
                    } else {
                        "公网或特殊用途地址"
                    },
                ))
                .child(result_row("sub-bin-ip", "输入 IP 二进制", info.ip_binary.clone()))
                .child(result_row(
                    "sub-bin-mask",
                    "子网掩码二进制",
                    info.mask_binary.clone(),
                ))
                .child(result_row(
                    "sub-bin-net",
                    "网络地址二进制",
                    info.network_binary.clone(),
                ));
        }
        card
    }

    fn render_capacity_tab(&self) -> impl IntoElement {
        let mut card = section_card("按所需可用主机数反推最小标准 IPv4 子网掩码")
            .child(Input::new(&self.cap_input));

        if let Some(err) = &self.cap_error {
            card = card.child(error_banner(err.clone()));
        } else if let Some((req, mask)) = &self.cap_result {
            let surplus = mask.usable_hosts.saturating_sub(*req);
            card = card
                .child(result_row("cap-cidr", "推荐 CIDR 前缀", format!("/{}", mask.prefix)))
                .child(result_row("cap-mask", "点分十进制掩码", mask.mask.to_string()))
                .child(result_row("cap-wild", "反掩码 (Wildcard)", mask.wildcard.to_string()))
                .child(result_row(
                    "cap-hosts",
                    "可用主机数 / 冗余主机数",
                    format!("{} / +{}", mask.usable_hosts, surplus),
                ))
                .child(result_row(
                    "cap-total",
                    "总地址数（含网络与广播）",
                    mask.total_addresses.to_string(),
                ))
                .child(result_row("cap-bin", "掩码二进制", mask.mask_binary.clone()));
        }
        card
    }

    fn render_mask_tab(&self) -> impl IntoElement {
        let mut card =
            section_card("CIDR 前缀 ↔ 点分十进制掩码双向换算").child(Input::new(&self.mask_input));

        if let Some(err) = &self.mask_error {
            card = card.child(error_banner(err.clone()));
        } else if let Some(mask) = &self.mask_result {
            card = card
                .child(result_row("m-cidr", "CIDR 前缀", format!("/{}", mask.prefix)))
                .child(result_row("m-dotted", "点分十进制掩码", mask.mask.to_string()))
                .child(result_row("m-wild", "反掩码 (Wildcard)", mask.wildcard.to_string()))
                .child(result_row("m-total", "总地址数", mask.total_addresses.to_string()))
                .child(result_row("m-usable", "可用主机数", mask.usable_hosts.to_string()))
                .child(result_row(
                    "m-reserved",
                    "保留地址数",
                    mask.reserved_addresses.to_string(),
                ))
                .child(result_row("m-bin", "掩码二进制", mask.mask_binary.clone()));
        }
        card
    }

    fn render_split_summarize_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        // 左侧：子网划分
        let mut split_card = section_card("子网划分（等分）")
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(Input::new(&self.split_parent_input))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                TabBar::new("split-mode")
                                    .segmented()
                                    .selected_index(if self.split_by_count { 1 } else { 0 })
                                    .on_click(cx.listener(|this, idx: &usize, _, cx| {
                                        this.split_by_count = *idx == 1;
                                        this.run_split(cx);
                                    }))
                                    .child(Tab::new().label("按目标前缀"))
                                    .child(Tab::new().label("按子网数量")),
                            )
                            .child(div().w(px(110.0)).child(Input::new(&self.split_param_input)))
                            .child(
                                Button::new("btn-split")
                                    .primary()
                                    .small()
                                    .label("划分")
                                    .on_click(cx.listener(|this, _, _, cx| this.run_split(cx))),
                            )
                            .child(
                                Button::new("btn-split-copy")
                                    .outline()
                                    .small()
                                    .label("复制全部")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if this.split_results.is_empty() {
                                            return;
                                        }
                                        let text = this
                                            .split_results
                                            .iter()
                                            .map(|s| {
                                                format!(
                                                    "{}\t{}\t可用 {}",
                                                    s.cidr_string(),
                                                    s.usable_range_string(),
                                                    s.usable_hosts
                                                )
                                            })
                                            .collect::<Vec<_>>()
                                            .join("\n");
                                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                                        this.split_notice = Some(format!(
                                            "已复制 {} 条子网划分结果",
                                            this.split_results.len()
                                        ));
                                        cx.notify();
                                    })),
                            ),
                    ),
            );

        if let Some(err) = &self.split_error {
            split_card = split_card.child(error_banner(err.clone()));
        }
        if let Some(msg) = &self.split_notice {
            split_card = split_card.child(info_banner(msg.clone()));
        }

        if !self.split_results.is_empty() {
            split_card = split_card.child(
                div()
                    .text_xs()
                    .text_color(theme::text_muted())
                    .child(format!("共划出 {} 个子网（展示前 256 条，复制包含全部）", self.split_results.len())),
            );
            split_card = split_card.child(
                div()
                    .id("split-table-scroll")
                    .max_h(px(320.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .children(self.split_results.iter().take(256).enumerate().map(|(i, s)| {
                        div()
                            .px(px(10.0))
                            .py(px(6.0))
                            .rounded(px(6.0))
                            .bg(theme::bg_subtle())
                            .flex()
                            .items_center()
                            .justify_between()
                            .text_xs()
                            .font_family(theme::mono_font_family())
                            .child(format!("#{}  {}", i + 1, s.cidr_string()))
                            .child(
                                div()
                                    .text_color(theme::text_secondary())
                                    .child(format!("{}  (可用 {})", s.usable_range_string(), s.usable_hosts)),
                            )
                    })),
            );
        }

        // 右侧：CIDR 汇总
        let mut sum_card = section_card("网段汇总 / 聚合（Supernet）")
            .child(Textarea::new(&self.sum_input).h(px(140.0)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        Button::new("btn-summarize")
                            .primary()
                            .small()
                            .label("开始汇总")
                            .on_click(cx.listener(|this, _, _, cx| this.run_summarize(cx))),
                    )
                    .child(
                        Button::new("btn-sum-copy")
                            .outline()
                            .small()
                            .label("复制聚合列表")
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(res) = &this.sum_result {
                                    let text = res
                                        .aggregated
                                        .iter()
                                        .map(|s| s.cidr_string())
                                        .collect::<Vec<_>>()
                                        .join("\n");
                                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                                    this.sum_notice = Some("已复制无损聚合 CIDR 列表".into());
                                    cx.notify();
                                }
                            })),
                    ),
            );

        if let Some(err) = &self.sum_error {
            sum_card = sum_card.child(error_banner(err.clone()));
        }
        if let Some(msg) = &self.sum_notice {
            sum_card = sum_card.child(info_banner(msg.clone()));
        }
        if let Some(res) = &self.sum_result {
            if let Some(sup) = &res.supernet {
                sum_card = sum_card.child(result_row(
                    "sum-supernet",
                    "最小包围单网段",
                    sup.cidr_string(),
                ));
            }
            sum_card = sum_card
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text_secondary())
                        .child(format!("无损聚合结果（{} 条）：", res.aggregated.len())),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .children(res.aggregated.iter().enumerate().map(|(i, s)| {
                            result_row(
                                ("sum-agg", i),
                                format!("网段 #{}", i + 1),
                                format!("{}（可用 {}）", s.cidr_string(), s.usable_hosts),
                            )
                        })),
                );
        }

        div()
            .w_full()
            .flex()
            .gap(px(16.0))
            .child(div().flex_1().min_w_0().child(split_card))
            .child(div().flex_1().min_w_0().child(sum_card))
    }
}

impl Render for SubnetView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = div()
            .id("subnet-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(px(24.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                TabBar::new("subnet-tabs")
                    .segmented()
                    .selected_index(self.active_tab)
                    .on_click(cx.listener(|this, idx: &usize, _, cx| {
                        this.active_tab = *idx;
                        cx.notify();
                    }))
                    .child(Tab::new().label("网段解析"))
                    .child(Tab::new().label("按主机数反推"))
                    .child(Tab::new().label("掩码互转"))
                    .child(Tab::new().label("子网划分 / 汇总")),
            );

        root = match self.active_tab {
            0 => root.child(self.render_info_tab()),
            1 => root.child(self.render_capacity_tab()),
            2 => root.child(self.render_mask_tab()),
            _ => root.child(self.render_split_summarize_tab(cx)),
        };

        root
    }
}

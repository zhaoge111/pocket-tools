//! 时间戳转换视图（顶部实时时钟 + 常用时区选择 + 左右双栏双向转换）。

use std::time::Duration;

use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Task,
    Window, div, px,
};
use tools_core::timestamp::{
    DateToTimestampResult, NowSnapshot, TimestampToDateResult, TimestampUnit, TimezoneChoice,
    date_to_timestamp, now_snapshot, timestamp_to_date,
};

use crate::{
    components::{error_banner::error_banner, result_row::result_row, section_card::section_card},
    theme,
};

const UNITS: &[TimestampUnit] = &[
    TimestampUnit::Auto,
    TimestampUnit::Seconds,
    TimestampUnit::Milliseconds,
    TimestampUnit::Microseconds,
    TimestampUnit::Nanoseconds,
];

pub struct TimestampView {
    now: NowSnapshot,
    clock_paused: bool,
    tz_index: usize,
    unit_index: usize,

    ts_input: Entity<InputState>,
    ts_result: Option<TimestampToDateResult>,
    ts_error: Option<String>,

    date_input: Entity<InputState>,
    date_result: Option<DateToTimestampResult>,
    date_error: Option<String>,

    _clock_task: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl TimestampView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let initial_now = now_snapshot();
        let ts_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("输入时间戳，如 1700000000 或 1700000000000")
                .default_value(initial_now.unix_seconds.to_string())
        });
        let date_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("如 2026-12-15 13:30:00 / ISO8601 / RFC3339")
                .default_value(initial_now.local_formatted.clone())
        });

        let sub1 = cx.subscribe_in(&ts_input, window, |this, _, event, _, cx| {
            if matches!(event, InputEvent::Change | InputEvent::PressEnter { .. }) {
                this.convert_ts(cx);
            }
        });
        let sub2 = cx.subscribe_in(&date_input, window, |this, _, event, _, cx| {
            if matches!(event, InputEvent::Change | InputEvent::PressEnter { .. }) {
                this.convert_date(cx);
            }
        });

        // 每秒刷新顶部实时时钟
        let clock_task = cx.spawn(async |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_secs(1))
                .await;
            let alive = this.update(cx, |view, cx| {
                if !view.clock_paused {
                    view.now = now_snapshot();
                    cx.notify();
                }
            });
            if alive.is_err() {
                break;
            }
        });

        let mut view = Self {
            now: initial_now,
            clock_paused: false,
            tz_index: 0,
            unit_index: 0,
            ts_input,
            ts_result: None,
            ts_error: None,
            date_input,
            date_result: None,
            date_error: None,
            _clock_task: clock_task,
            _subscriptions: vec![sub1, sub2],
        };
        view.convert_ts(cx);
        view.convert_date(cx);
        view
    }

    fn current_tz(&self) -> TimezoneChoice {
        TimezoneChoice::ALL[self.tz_index]
    }

    fn current_unit(&self) -> TimestampUnit {
        UNITS[self.unit_index]
    }

    fn convert_ts(&mut self, cx: &mut Context<Self>) {
        let raw = self.ts_input.read(cx).value().to_string();
        if raw.trim().is_empty() {
            self.ts_result = None;
            self.ts_error = None;
            cx.notify();
            return;
        }
        match timestamp_to_date(&raw, self.current_unit(), self.current_tz()) {
            Ok(res) => {
                self.ts_result = Some(res);
                self.ts_error = None;
            }
            Err(err) => {
                self.ts_result = None;
                self.ts_error = Some(err.to_string());
            }
        }
        cx.notify();
    }

    fn convert_date(&mut self, cx: &mut Context<Self>) {
        let raw = self.date_input.read(cx).value().to_string();
        if raw.trim().is_empty() {
            self.date_result = None;
            self.date_error = None;
            cx.notify();
            return;
        }
        match date_to_timestamp(&raw, self.current_tz()) {
            Ok(res) => {
                self.date_result = Some(res);
                self.date_error = None;
            }
            Err(err) => {
                self.date_result = None;
                self.date_error = Some(err.to_string());
            }
        }
        cx.notify();
    }
}

impl Render for TimestampView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sec_str = self.now.unix_seconds.to_string();
        let ms_str = self.now.unix_millis.to_string();
        let local_str = self.now.local_formatted.clone();

        // 顶部实时时钟卡片
        let live_card = section_card("当前实时时间").child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(16.0))
                        .child(self.render_clock_chip("本地时间", local_str.clone(), "copy-now-local"))
                        .child(self.render_clock_chip("秒 (s)", sec_str.clone(), "copy-now-sec"))
                        .child(self.render_clock_chip("毫秒 (ms)", ms_str.clone(), "copy-now-ms")),
                )
                .child(
                    Button::new("toggle-clock")
                        .outline()
                        .small()
                        .label(if self.clock_paused { "继续刷新" } else { "暂停时钟" })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.clock_paused = !this.clock_paused;
                            if !this.clock_paused {
                                this.now = now_snapshot();
                            }
                            cx.notify();
                        })),
                ),
        );

        // 公共时区切换条
        let tz_bar = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .text_sm()
                    .text_color(theme::text_secondary())
                    .child("目标 / 默认时区"),
            )
            .child(
                TabBar::new("tz-selector")
                    .segmented()
                    .selected_index(self.tz_index)
                    .on_click(cx.listener(|this, idx: &usize, _, cx| {
                        this.tz_index = *idx;
                        this.convert_ts(cx);
                        this.convert_date(cx);
                    }))
                    .children(
                        TimezoneChoice::ALL
                            .iter()
                            .map(|tz| Tab::new().label(tz.label_zh())),
                    ),
            );

        // 左卡：时间戳 -> 日期时间
        let mut left_card = section_card("时间戳 → 日期时间")
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().flex_1().child(Input::new(&self.ts_input)))
                    .child(
                        Button::new("fill-now-ts")
                            .outline()
                            .small()
                            .label("填入当前秒")
                            .on_click(cx.listener(|this, _, window, cx| {
                                let s = now_snapshot().unix_seconds.to_string();
                                this.ts_input.update(cx, |st, cx| st.set_value(s, window, cx));
                                this.convert_ts(cx);
                            })),
                    ),
            )
            .child(
                TabBar::new("ts-unit-selector")
                    .segmented()
                    .selected_index(self.unit_index)
                    .on_click(cx.listener(|this, idx: &usize, _, cx| {
                        this.unit_index = *idx;
                        this.convert_ts(cx);
                    }))
                    .children(UNITS.iter().map(|u| Tab::new().label(u.label_zh()))),
            );

        if let Some(err) = &self.ts_error {
            left_card = left_card.child(error_banner(err.clone()));
        } else if let Some(res) = &self.ts_result {
            left_card = left_card
                .child(result_row("ts-res-unit", "识别精度", res.detected_unit.label_zh()))
                .child(result_row(
                    "ts-res-sel",
                    format!("目标时区 ({})", self.current_tz().label_zh()),
                    res.selected_tz_formatted.clone(),
                ))
                .child(result_row("ts-res-local", "本地时间", res.local_formatted.clone()))
                .child(result_row("ts-res-utc", "UTC 时间", res.utc_formatted.clone()))
                .child(result_row("ts-res-rfc", "RFC 3339 / ISO 8601", res.rfc3339.clone()))
                .child(result_row(
                    "ts-res-meta",
                    "星期 / 相对时间",
                    format!("{} · {}", res.weekday_zh, res.relative_desc),
                ));
        }

        // 右卡：日期时间 -> 时间戳
        let mut right_card = section_card("日期时间 → 时间戳").child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().flex_1().child(Input::new(&self.date_input)))
                .child(
                    Button::new("fill-now-date")
                        .outline()
                        .small()
                        .label("填入当前时间")
                        .on_click(cx.listener(|this, _, window, cx| {
                            let s = now_snapshot().local_formatted;
                            this.date_input
                                .update(cx, |st, cx| st.set_value(s, window, cx));
                            this.convert_date(cx);
                        })),
                ),
        );

        if let Some(err) = &self.date_error {
            right_card = right_card.child(error_banner(err.clone()));
        } else if let Some(res) = &self.date_result {
            right_card = right_card
                .child(result_row("dt-res-s", "秒 (s)", res.seconds.to_string()))
                .child(result_row(
                    "dt-res-ms",
                    "毫秒 (ms)",
                    res.milliseconds.to_string(),
                ))
                .child(result_row(
                    "dt-res-us",
                    "微秒 (µs)",
                    res.microseconds.to_string(),
                ))
                .child(result_row(
                    "dt-res-ns",
                    "纳秒 (ns)",
                    res.nanoseconds.to_string(),
                ))
                .child(result_row(
                    "dt-res-rfc",
                    "标准 RFC 3339",
                    res.normalized_rfc3339.clone(),
                ));
        }

        div()
            .id("timestamp-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(px(24.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(live_card)
            .child(tz_bar)
            .child(
                div()
                    .w_full()
                    .flex()
                    .gap(px(16.0))
                    .child(div().flex_1().min_w_0().child(left_card))
                    .child(div().flex_1().min_w_0().child(right_card)),
            )
    }
}

impl TimestampView {
    fn render_clock_chip(
        &self,
        label: &'static str,
        value: String,
        btn_id: &'static str,
    ) -> impl IntoElement {
        let copy_val = value.clone();
        div()
            .px(px(12.0))
            .py(px(8.0))
            .rounded(px(8.0))
            .bg(theme::bg_subtle())
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(div().text_xs().text_color(theme::text_secondary()).child(label))
            .child(
                div()
                    .font_family(theme::mono_font_family())
                    .text_sm()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(theme::text_primary())
                    .child(value),
            )
            .child(
                Button::new(btn_id)
                    .ghost()
                    .xsmall()
                    .label("复制")
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy_val.clone()));
                    }),
            )
    }
}

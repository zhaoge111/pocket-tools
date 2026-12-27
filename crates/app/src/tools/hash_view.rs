//! 文件哈希计算视图（多文件队列、大文件 4 MiB 单次流式 4 合 1 计算、进度/取消、TSV 复制与 CSV 导出）。

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::{
    ClipboardItem, Context, Div, ExternalPaths, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Task, Window, div,
    px, relative,
};
use tools_core::ToolError;
use tools_core::hash_tool::{
    FileHashes, HashExportRow, HashProgress, HashVisibility, export_csv_with_bom, export_tsv,
    format_byte_size, hash_file,
};

use crate::{
    components::{
        error_banner::{error_banner, info_banner},
        result_row::result_row,
    },
    theme,
};

enum ItemState {
    Queued,
    Running(HashProgress),
    Done(FileHashes),
    Cancelled,
    Failed(String),
}

struct HashQueueItem {
    id: u64,
    path: PathBuf,
    file_name: String,
    file_size: u64,
    state: ItemState,
}

struct ActiveJob {
    item_id: u64,
    cancel: Arc<AtomicBool>,
    _poll_task: Task<()>,
}

pub struct HashView {
    next_id: u64,
    items: Vec<HashQueueItem>,
    active_job: Option<ActiveJob>,

    /// 勾选框仅控制显示与导出列（后台单次读盘始终算出全部 4 种，切换零等待）
    visibility: HashVisibility,
    uppercase: bool,

    notice: Option<String>,
    error: Option<String>,
}

impl HashView {
    pub fn new(_window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self {
            next_id: 1,
            items: Vec::new(),
            active_job: None,
            visibility: HashVisibility::default(),
            uppercase: false,
            notice: None,
            error: None,
        }
    }

    fn pick_files(&mut self, cx: &mut Context<Self>) {
        if let Some(paths) = rfd::FileDialog::new().pick_files() {
            self.enqueue_paths(paths, cx);
        }
    }

    fn enqueue_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.error = None;
        let mut added = 0usize;
        let mut skipped_dirs = 0usize;
        let mut skipped_dups = 0usize;
        let mut read_errs = 0usize;

        for path in paths {
            let meta = match std::fs::metadata(&path) {
                Ok(m) => m,
                Err(_) => {
                    read_errs += 1;
                    continue;
                }
            };
            if meta.is_dir() {
                skipped_dirs += 1;
                continue;
            }
            if self.items.iter().any(|it| it.path == path) {
                skipped_dups += 1;
                continue;
            }

            let file_name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            let id = self.next_id;
            self.next_id += 1;

            self.items.push(HashQueueItem {
                id,
                path,
                file_name,
                file_size: meta.len(),
                state: ItemState::Queued,
            });
            added += 1;
        }

        let mut notes = Vec::new();
        if added > 0 {
            notes.push(format!("已加入 {added} 个文件到计算队列"));
        }
        if skipped_dirs > 0 {
            notes.push(format!("已跳过 {skipped_dirs} 个文件夹（仅支持文件）"));
        }
        if skipped_dups > 0 {
            notes.push(format!("已忽略 {skipped_dups} 个重复文件"));
        }
        if read_errs > 0 {
            notes.push(format!("{read_errs} 个路径无法访问"));
        }
        if !notes.is_empty() {
            self.notice = Some(notes.join("；"));
        }

        self.kick_next_job(cx);
        cx.notify();
    }

    fn kick_next_job(&mut self, cx: &mut Context<Self>) {
        if self.active_job.is_some() {
            return;
        }

        let Some(idx) = self
            .items
            .iter()
            .position(|it| matches!(it.state, ItemState::Queued))
        else {
            return;
        };

        let item_id = self.items[idx].id;
        let path = self.items[idx].path.clone();
        let total_bytes = self.items[idx].file_size;

        self.items[idx].state = ItemState::Running(HashProgress {
            bytes_read: 0,
            total_bytes,
            bytes_per_sec: 0.0,
        });

        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_worker = cancel.clone();

        let shared_progress = Arc::new(Mutex::new(HashProgress {
            bytes_read: 0,
            total_bytes,
            bytes_per_sec: 0.0,
        }));
        let progress_worker = shared_progress.clone();

        let shared_result = Arc::new(Mutex::new(None));
        let result_worker = shared_result.clone();

        // 在独立 OS 线程中流式读取大文件，确保 GPUI 主渲染与异步调度器完全零阻塞
        std::thread::spawn(move || {
            let res = hash_file(&path, &cancel_worker, |p| {
                if let Ok(mut guard) = progress_worker.lock() {
                    *guard = p;
                }
            });
            if let Ok(mut guard) = result_worker.lock() {
                *guard = Some(res);
            }
        });

        let poll_task = cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(80))
                .await;

            let maybe_done = shared_result.lock().ok().and_then(|mut g| g.take());
            let latest_progress = shared_progress.lock().ok().map(|g| *g);

            let keep_going = this.update(cx, |view, cx| {
                if let Some(res) = maybe_done {
                    if let Some(item) = view.items.iter_mut().find(|it| it.id == item_id) {
                        item.state = match res {
                            Ok(hashes) => ItemState::Done(hashes),
                            Err(ToolError::Cancelled) => ItemState::Cancelled,
                            Err(err) => ItemState::Failed(err.to_string()),
                        };
                    }
                    if view.active_job.as_ref().is_some_and(|j| j.item_id == item_id) {
                        view.active_job = None;
                    }
                    view.kick_next_job(cx);
                    cx.notify();
                    return false;
                }

                if let Some(p) = latest_progress {
                    if let Some(item) = view.items.iter_mut().find(|it| it.id == item_id) {
                        if matches!(item.state, ItemState::Running(_)) {
                            item.state = ItemState::Running(p);
                            cx.notify();
                        }
                    }
                }
                true
            });

            match keep_going {
                Ok(true) => {}
                _ => break,
            }
        });

        self.active_job = Some(ActiveJob {
            item_id,
            cancel,
            _poll_task: poll_task,
        });
    }

    fn cancel_current(&mut self, cx: &mut Context<Self>) {
        if let Some(job) = &self.active_job {
            job.cancel.store(true, Ordering::Relaxed);
            self.notice = Some("正在取消当前文件计算...".into());
            cx.notify();
        }
    }

    fn retry_item(&mut self, item_id: u64, cx: &mut Context<Self>) {
        if let Some(item) = self.items.iter_mut().find(|it| it.id == item_id) {
            item.state = ItemState::Queued;
            self.kick_next_job(cx);
            cx.notify();
        }
    }

    fn remove_item(&mut self, item_id: u64, cx: &mut Context<Self>) {
        if let Some(job) = &self.active_job {
            if job.item_id == item_id {
                job.cancel.store(true, Ordering::Relaxed);
                self.active_job = None;
            }
        }
        self.items.retain(|it| it.id != item_id);
        self.kick_next_job(cx);
        cx.notify();
    }

    fn clear_all(&mut self, cx: &mut Context<Self>) {
        if let Some(job) = self.active_job.take() {
            job.cancel.store(true, Ordering::Relaxed);
        }
        self.items.clear();
        self.notice = None;
        self.error = None;
        cx.notify();
    }

    fn completed_export_rows(&self) -> Vec<HashExportRow<'_>> {
        self.items
            .iter()
            .filter_map(|it| match &it.state {
                ItemState::Done(hashes) => Some(HashExportRow {
                    file_name: &it.file_name,
                    byte_len: it.file_size,
                    hashes,
                }),
                _ => None,
            })
            .collect()
    }

    fn copy_tsv(&mut self, cx: &mut Context<Self>) {
        let (count, tsv) = {
            let rows = self.completed_export_rows();
            if rows.is_empty() {
                drop(rows);
                self.error = Some("暂无已计算完成的文件可供复制".into());
                cx.notify();
                return;
            }
            (rows.len(), export_tsv(&rows, self.visibility, self.uppercase))
        };
        cx.write_to_clipboard(ClipboardItem::new_string(tsv));
        self.error = None;
        self.notice = Some(format!(
            "已复制 {count} 条 TSV 表格记录（可直接粘贴到 Excel 自动分列）"
        ));
        cx.notify();
    }

    fn export_csv(&mut self, cx: &mut Context<Self>) {
        let rows = self.completed_export_rows();
        if rows.is_empty() {
            self.error = Some("暂无已计算完成的文件可供导出".into());
            cx.notify();
            return;
        }
        let csv = export_csv_with_bom(&rows, self.visibility, self.uppercase);
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("file-hashes.csv")
            .add_filter("CSV 表格", &["csv"])
            .save_file()
        {
            match std::fs::write(&path, csv.as_bytes()) {
                Ok(_) => {
                    self.error = None;
                    self.notice = Some(format!("已导出 CSV 到 {}", path.display()));
                }
                Err(e) => {
                    self.error = Some(format!("导出 CSV 失败：{e}"));
                }
            }
            cx.notify();
        }
    }

    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_running = self.active_job.is_some();

        let mut right_actions = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .child(
                TabBar::new("hash-case")
                    .segmented()
                    .selected_index(if self.uppercase { 1 } else { 0 })
                    .on_click(cx.listener(|this, idx: &usize, _, cx| {
                        this.uppercase = *idx == 1;
                        cx.notify();
                    }))
                    .child(Tab::new().label("小写"))
                    .child(Tab::new().label("大写")),
            )
            .child(
                Button::new("hash-copy-tsv")
                    .outline()
                    .small()
                    .label("复制表格 (TSV)")
                    .on_click(cx.listener(|this, _, _, cx| this.copy_tsv(cx))),
            )
            .child(
                Button::new("hash-export-csv")
                    .outline()
                    .small()
                    .label("导出 CSV")
                    .on_click(cx.listener(|this, _, _, cx| this.export_csv(cx))),
            );

        if is_running {
            right_actions = right_actions.child(
                Button::new("hash-cancel-cur")
                    .outline()
                    .small()
                    .label("取消当前")
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_current(cx))),
            );
        }

        right_actions = right_actions.child(
            Button::new("hash-clear-all")
                .ghost()
                .small()
                .label("清空列表")
                .on_click(cx.listener(|this, _, _, cx| this.clear_all(cx))),
        );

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
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        Button::new("hash-pick-files")
                            .primary()
                            .small()
                            .label("选择文件（可多选）")
                            .on_click(cx.listener(|this, _, _, cx| this.pick_files(cx))),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                Checkbox::new("hash-show-md5")
                                    .label("MD5")
                                    .checked(self.visibility.md5)
                                    .on_change(cx.listener(|this, v: &bool, _, cx| {
                                        this.visibility.md5 = *v;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Checkbox::new("hash-show-sha1")
                                    .label("SHA-1")
                                    .checked(self.visibility.sha1)
                                    .on_change(cx.listener(|this, v: &bool, _, cx| {
                                        this.visibility.sha1 = *v;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Checkbox::new("hash-show-sha256")
                                    .label("SHA-256")
                                    .checked(self.visibility.sha256)
                                    .on_change(cx.listener(|this, v: &bool, _, cx| {
                                        this.visibility.sha256 = *v;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Checkbox::new("hash-show-sha512")
                                    .label("SHA-512")
                                    .checked(self.visibility.sha512)
                                    .on_change(cx.listener(|this, v: &bool, _, cx| {
                                        this.visibility.sha512 = *v;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(right_actions)
    }

    fn render_item_card(&self, item: &HashQueueItem, cx: &mut Context<Self>) -> Div {
        let item_id = item.id;

        let (status_label, status_color) = match &item.state {
            ItemState::Queued => ("排队等待中".to_string(), theme::text_muted()),
            ItemState::Running(p) => {
                let speed_mb = p.bytes_per_sec / (1024.0 * 1024.0);
                let eta = p
                    .eta_seconds()
                    .map(|s| format!(" · 剩余约 {s}s"))
                    .unwrap_or_default();
                (
                    format!("计算中 {:.1}% · {:.1} MB/s{}", p.percent(), speed_mb, eta),
                    theme::accent_primary(),
                )
            }
            ItemState::Done(h) => (
                format!("已完成 · 耗时 {:.2}s", (h.elapsed_ms as f64) / 1000.0),
                theme::success_text(),
            ),
            ItemState::Cancelled => ("已取消".to_string(), theme::text_muted()),
            ItemState::Failed(_) => ("计算失败".to_string(), theme::error_text()),
        };

        let mut header_right = div().flex().items_center().gap(px(8.0)).child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(status_color)
                .child(status_label),
        );

        match &item.state {
            ItemState::Running(_) => {
                header_right = header_right.child(
                    Button::new(("hash-cancel-row", item_id as usize))
                        .ghost()
                        .xsmall()
                        .label("取消")
                        .on_click(cx.listener(|this, _, _, cx| this.cancel_current(cx))),
                );
            }
            ItemState::Cancelled | ItemState::Failed(_) => {
                header_right = header_right.child(
                    Button::new(("hash-retry-row", item_id as usize))
                        .ghost()
                        .xsmall()
                        .label("重试")
                        .on_click(cx.listener(move |this, _, _, cx| this.retry_item(item_id, cx))),
                );
            }
            _ => {}
        }

        header_right = header_right.child(
            Button::new(("hash-remove-row", item_id as usize))
                .ghost()
                .xsmall()
                .label("移除")
                .on_click(cx.listener(move |this, _, _, cx| this.remove_item(item_id, cx))),
        );

        let mut card = div()
            .w_full()
            .p(px(16.0))
            .bg(theme::bg_surface())
            .border_1()
            .border_color(theme::border_default())
            .rounded(px(10.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme::text_primary())
                                            .child(item.file_name.clone()),
                                    )
                                    .child(
                                        div()
                                            .px(px(6.0))
                                            .py(px(1.0))
                                            .rounded(px(4.0))
                                            .bg(theme::bg_subtle())
                                            .text_xs()
                                            .font_family(theme::mono_font_family())
                                            .text_color(theme::text_secondary())
                                            .child(format_byte_size(item.file_size)),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_muted())
                                    .child(item.path.display().to_string()),
                            ),
                    )
                    .child(header_right),
            );

        match &item.state {
            ItemState::Running(p) => {
                let ratio = (p.percent() / 100.0) as f32;
                card = card
                    .child(
                        div()
                            .w_full()
                            .h(px(6.0))
                            .rounded(px(999.0))
                            .bg(theme::bg_subtle())
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(ratio))
                                    .bg(theme::accent_primary())
                                    .rounded(px(999.0)),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_family(theme::mono_font_family())
                            .text_color(theme::text_secondary())
                            .child(format!(
                                "已读取 {} / {}",
                                format_byte_size(p.bytes_read),
                                format_byte_size(p.total_bytes)
                            )),
                    );
            }
            ItemState::Done(hashes) => {
                let mut any_visible = false;
                if self.visibility.md5 {
                    any_visible = true;
                    card = card.child(result_row(
                        ("hash-cp-md5", item_id as usize),
                        "MD5",
                        hashes.format_md5(self.uppercase),
                    ));
                }
                if self.visibility.sha1 {
                    any_visible = true;
                    card = card.child(result_row(
                        ("hash-cp-sha1", item_id as usize),
                        "SHA-1",
                        hashes.format_sha1(self.uppercase),
                    ));
                }
                if self.visibility.sha256 {
                    any_visible = true;
                    card = card.child(result_row(
                        ("hash-cp-sha256", item_id as usize),
                        "SHA-256",
                        hashes.format_sha256(self.uppercase),
                    ));
                }
                if self.visibility.sha512 {
                    any_visible = true;
                    card = card.child(result_row(
                        ("hash-cp-sha512", item_id as usize),
                        "SHA-512",
                        hashes.format_sha512(self.uppercase),
                    ));
                }
                if !any_visible {
                    card = card.child(
                        div()
                            .text_xs()
                            .text_color(theme::text_muted())
                            .child("已在顶部取消全部算法勾选；勾选任意算法即可立即显示（无需重新读盘）"),
                    );
                }
            }
            ItemState::Failed(msg) => {
                card = card.child(error_banner(msg.clone()));
            }
            ItemState::Queued | ItemState::Cancelled => {}
        }

        card
    }
}

impl Render for HashView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = div()
            .id("hash-view-root")
            .size_full()
            .p(px(20.0))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.enqueue_paths(paths.paths().to_vec(), cx);
            }))
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(self.render_toolbar(cx));

        if let Some(err) = &self.error {
            root = root.child(error_banner(err.clone()));
        } else if let Some(msg) = &self.notice {
            root = root.child(info_banner(msg.clone()));
        }

        if self.items.is_empty() {
            // 空态大拖拽区
            root = root.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .bg(theme::bg_surface())
                    .border_1()
                    .border_color(theme::border_hover())
                    .rounded(px(12.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text_primary())
                            .child("将一个或多个文件拖拽到此处"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme::text_secondary())
                            .child("采用 1 MiB 流式分块 + 4 核并行流水线，单次读盘同时算出 MD5 / SHA-1 / SHA-256 / SHA-512，支持数十 GB 超大文件"),
                    )
                    .child(
                        Button::new("hash-empty-pick")
                            .primary()
                            .label("选择本地文件")
                            .on_click(cx.listener(|this, _, _, cx| this.pick_files(cx))),
                    ),
            );
        } else {
            // 有任务时：顶部细长提示条 + 可滚动任务列表
            let done_count = self
                .items
                .iter()
                .filter(|it| matches!(it.state, ItemState::Done(_)))
                .count();

            let mut item_cards = Vec::with_capacity(self.items.len());
            for it in &self.items {
                item_cards.push(self.render_item_card(it, cx));
            }

            root = root
                .child(
                    div()
                        .w_full()
                        .px(px(14.0))
                        .py(px(8.0))
                        .rounded(px(8.0))
                        .bg(theme::bg_subtle())
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .text_color(theme::text_secondary())
                        .child(format!(
                            "队列共 {} 个文件（已完成 {} 个）· 可继续向窗口任意位置拖入更多文件追加计算",
                            self.items.len(),
                            done_count
                        ))
                        .child("提示：切换顶部算法勾选或大小写立即生效，不会重新读取磁盘"),
                )
                .child(
                    div()
                        .id("hash-items-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .children(item_cards),
                );
        }

        root
    }
}

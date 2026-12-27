//! 大文件流式哈希计算（单次顺序读盘同时计算 MD5、SHA-1、SHA-256、SHA-512）与 TSV/CSV 导出。
//!
//! 设计特点：
//! - 固定 4 MiB 流式分块缓冲，无论文件是几 KB 还是几十 GB，内存占用恒定极低；
//! - 单次读盘同步更新全部 4 种摘要器，界面切换显示列或大小写时零等待、永不重读磁盘；
//! - 支持通过 `AtomicBool` 实时取消计算，以及节流进度回调（已读字节、总大小、吞吐速率）。

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use md5::Md5;
use sha1::Sha1;
use sha2::{Digest as _, Sha256, Sha512};

use crate::{ToolError, ToolResult};

/// 默认流式读盘缓冲区大小：4 MiB（兼顾 NVMe/SSD/HDD 顺序吞吐与极低恒定内存）。
pub const DEFAULT_BUFFER_SIZE: usize = 4 * 1024 * 1024;

/// 进度回调最小时间间隔，避免高速磁盘下过度刷新 UI。
const PROGRESS_THROTTLE: Duration = Duration::from_millis(80);

/// 单个文件的全部 4 种哈希计算结果（内部统一存小写十六进制）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileHashes {
    pub md5: String,
    pub sha1: String,
    pub sha256: String,
    pub sha512: String,
    pub byte_len: u64,
    pub elapsed_ms: u64,
}

impl FileHashes {
    pub fn format_md5(&self, uppercase: bool) -> String {
        format_hex_case(&self.md5, uppercase)
    }

    pub fn format_sha1(&self, uppercase: bool) -> String {
        format_hex_case(&self.sha1, uppercase)
    }

    pub fn format_sha256(&self, uppercase: bool) -> String {
        format_hex_case(&self.sha256, uppercase)
    }

    pub fn format_sha512(&self, uppercase: bool) -> String {
        format_hex_case(&self.sha512, uppercase)
    }
}

/// 控制界面展示与导出的算法列集合（后台始终一次性算出全部 4 种）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HashVisibility {
    pub md5: bool,
    pub sha1: bool,
    pub sha256: bool,
    pub sha512: bool,
}

impl Default for HashVisibility {
    fn default() -> Self {
        Self {
            md5: true,
            sha1: true,
            sha256: true,
            sha512: true,
        }
    }
}

/// 流式计算实时进度快照。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HashProgress {
    pub bytes_read: u64,
    pub total_bytes: u64,
    pub bytes_per_sec: f64,
}

impl HashProgress {
    pub fn percent(&self) -> f64 {
        if self.total_bytes == 0 {
            100.0
        } else {
            ((self.bytes_read as f64) / (self.total_bytes as f64) * 100.0).clamp(0.0, 100.0)
        }
    }

    pub fn eta_seconds(&self) -> Option<u64> {
        if self.bytes_per_sec <= 1.0 || self.bytes_read >= self.total_bytes {
            return None;
        }
        let remain = (self.total_bytes - self.bytes_read) as f64;
        Some((remain / self.bytes_per_sec).ceil() as u64)
    }
}

/// 表格导出单行数据。
#[derive(Debug, Clone, Copy)]
pub struct HashExportRow<'a> {
    pub file_name: &'a str,
    pub byte_len: u64,
    pub hashes: &'a FileHashes,
}

fn bytes_to_lower_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

pub fn format_hex_case(lower_hex: &str, uppercase: bool) -> String {
    if uppercase {
        lower_hex.to_ascii_uppercase()
    } else {
        lower_hex.to_string()
    }
}

/// 将字节大小格式化为人类易读字符串（例如 `1.42 GB`）。
pub fn format_byte_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;

    let b = bytes as f64;
    if b >= TB {
        format!("{:.2} TB", b / TB)
    } else if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.2} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// 对任意流式 `Read` 执行单次遍历 4 合 1 哈希计算。
pub fn hash_reader<R, F>(
    mut reader: R,
    total_bytes: u64,
    cancel: &AtomicBool,
    mut on_progress: F,
) -> ToolResult<FileHashes>
where
    R: Read,
    F: FnMut(HashProgress),
{
    let mut md5 = Md5::new();
    let mut sha1 = Sha1::new();
    let mut sha256 = Sha256::new();
    let mut sha512 = Sha512::new();

    let mut buf = vec![0u8; DEFAULT_BUFFER_SIZE];
    let started = Instant::now();
    let mut last_report = started;
    let mut bytes_read: u64 = 0;

    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(ToolError::Cancelled);
        }

        let n = reader
            .read(&mut buf)
            .map_err(|e| ToolError::Compute(format!("读取文件流失败：{e}")))?;
        if n == 0 {
            break;
        }

        let chunk = &buf[..n];
        md5.update(chunk);
        sha1.update(chunk);
        sha256.update(chunk);
        sha512.update(chunk);

        bytes_read += n as u64;

        let now = Instant::now();
        if now.duration_since(last_report) >= PROGRESS_THROTTLE {
            let elapsed_sec = now.duration_since(started).as_secs_f64().max(0.001);
            on_progress(HashProgress {
                bytes_read,
                total_bytes: total_bytes.max(bytes_read),
                bytes_per_sec: (bytes_read as f64) / elapsed_sec,
            });
            last_report = now;
        }
    }

    if cancel.load(Ordering::Relaxed) {
        return Err(ToolError::Cancelled);
    }

    let elapsed = started.elapsed();
    let elapsed_sec = elapsed.as_secs_f64().max(0.001);
    on_progress(HashProgress {
        bytes_read,
        total_bytes: total_bytes.max(bytes_read),
        bytes_per_sec: (bytes_read as f64) / elapsed_sec,
    });

    Ok(FileHashes {
        md5: bytes_to_lower_hex(md5.finalize().as_slice()),
        sha1: bytes_to_lower_hex(sha1.finalize().as_slice()),
        sha256: bytes_to_lower_hex(sha256.finalize().as_slice()),
        sha512: bytes_to_lower_hex(sha512.finalize().as_slice()),
        byte_len: bytes_read,
        elapsed_ms: elapsed.as_millis() as u64,
    })
}

/// 对本地文件执行流式 4 合 1 哈希计算（拒绝文件夹，支持超大文件）。
pub fn hash_file<F>(path: &Path, cancel: &AtomicBool, on_progress: F) -> ToolResult<FileHashes>
where
    F: FnMut(HashProgress),
{
    let meta = std::fs::metadata(path)
        .map_err(|e| ToolError::InvalidInput(format!("无法访问文件 {}：{e}", path.display())))?;
    if meta.is_dir() {
        return Err(ToolError::InvalidInput(format!(
            "\"{}\" 是文件夹，已跳过（仅支持文件）",
            path.display()
        )));
    }
    let file = File::open(path)
        .map_err(|e| ToolError::Compute(format!("打开文件 {} 失败：{e}", path.display())))?;
    hash_reader(file, meta.len(), cancel, on_progress)
}

fn build_headers(vis: HashVisibility) -> Vec<&'static str> {
    let mut cols = vec!["文件名", "文件大小(字节)"];
    if vis.md5 {
        cols.push("MD5");
    }
    if vis.sha1 {
        cols.push("SHA-1");
    }
    if vis.sha256 {
        cols.push("SHA-256");
    }
    if vis.sha512 {
        cols.push("SHA-512");
    }
    cols
}

fn build_row_cells(row: &HashExportRow<'_>, vis: HashVisibility, uppercase: bool) -> Vec<String> {
    let mut cells = vec![row.file_name.to_string(), row.byte_len.to_string()];
    if vis.md5 {
        cells.push(row.hashes.format_md5(uppercase));
    }
    if vis.sha1 {
        cells.push(row.hashes.format_sha1(uppercase));
    }
    if vis.sha256 {
        cells.push(row.hashes.format_sha256(uppercase));
    }
    if vis.sha512 {
        cells.push(row.hashes.format_sha512(uppercase));
    }
    cells
}

/// 导出为 TSV（制表符分隔，适合直接复制到剪贴板并粘贴进 Excel 自动分列）。
pub fn export_tsv(rows: &[HashExportRow<'_>], vis: HashVisibility, uppercase: bool) -> String {
    let mut lines = Vec::with_capacity(rows.len() + 1);
    lines.push(build_headers(vis).join("\t"));
    for row in rows {
        let cells: Vec<String> = build_row_cells(row, vis, uppercase)
            .into_iter()
            .map(|c| c.replace(['\t', '\r', '\n'], " "))
            .collect();
        lines.push(cells.join("\t"));
    }
    lines.join("\n")
}

fn csv_escape(field: &str) -> String {
    if field.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

/// 导出为带 UTF-8 BOM 的标准 RFC 4180 CSV（Windows Excel 双击打开中文不乱码）。
pub fn export_csv_with_bom(
    rows: &[HashExportRow<'_>],
    vis: HashVisibility,
    uppercase: bool,
) -> String {
    let mut out = String::from("\u{FEFF}");
    out.push_str(
        &build_headers(vis)
            .into_iter()
            .map(csv_escape)
            .collect::<Vec<_>>()
            .join(","),
    );
    out.push_str("\r\n");

    for row in rows {
        let line = build_row_cells(row, vis, uppercase)
            .into_iter()
            .map(|c| csv_escape(&c))
            .collect::<Vec<_>>()
            .join(",");
        out.push_str(&line);
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn test_known_vectors_empty_and_abc() {
        let cancel = AtomicBool::new(false);

        let empty = hash_reader(Cursor::new(b""), 0, &cancel, |_| {}).unwrap();
        assert_eq!(empty.md5, "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(empty.sha1, "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(
            empty.sha256,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            empty.sha512,
            "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e"
        );

        let abc = hash_reader(Cursor::new(b"abc"), 3, &cancel, |_| {}).unwrap();
        assert_eq!(abc.md5, "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(abc.sha1, "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(
            abc.sha256,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            abc.sha512,
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
        );
        assert_eq!(abc.byte_len, 3);
    }

    #[test]
    fn test_cancel_stops_immediately() {
        let cancel = AtomicBool::new(true);
        let err = hash_reader(Cursor::new(vec![0u8; 1024]), 1024, &cancel, |_| {}).unwrap_err();
        assert_eq!(err, ToolError::Cancelled);
    }

    #[test]
    fn test_tsv_and_csv_export_escaping_and_filtering() {
        let cancel = AtomicBool::new(false);
        let hashes = hash_reader(Cursor::new(b"abc"), 3, &cancel, |_| {}).unwrap();
        let rows = [HashExportRow {
            file_name: "报告, \"v1\".iso",
            byte_len: 3,
            hashes: &hashes,
        }];
        let vis = HashVisibility {
            md5: true,
            sha1: false,
            sha256: true,
            sha512: false,
        };

        let tsv = export_tsv(&rows, vis, true);
        assert!(tsv.starts_with("文件名\t文件大小(字节)\tMD5\tSHA-256\n"));
        assert!(tsv.contains("900150983CD24FB0D6963F7D28E17F72"));
        assert!(!tsv.contains("A9993E36"));

        let csv = export_csv_with_bom(&rows, vis, false);
        assert!(csv.starts_with('\u{FEFF}'));
        assert!(csv.contains("\"报告, \"\"v1\"\".iso\",3,900150983cd24fb0d6963f7d28e17f72"));
    }
}

//! 声明式工具注册中心。
//!
//! 后续新增工具只需：
//! 1. 在 `tools-core` 添加纯算法模块；
//! 2. 在 `crates/app/src/tools/` 添加对应视图；
//! 3. 在下方 `ToolId`、`ALL_TOOLS`、`create_tool_view` 登记即可。

use gpui_kit::{AnyView, App, AppContext as _, Window};

use crate::tools::{
    base64_view::Base64View, hash_view::HashView, json_view::JsonView,
    password_view::PasswordView, subnet_view::SubnetView, timestamp_view::TimestampView,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolId {
    Subnet,
    Json,
    Timestamp,
    Password,
    Base64,
    FileHash,
}

#[derive(Debug, Clone, Copy)]
pub struct ToolMeta {
    pub id: ToolId,
    pub name: &'static str,
    pub badge_text: &'static str,
    pub summary: &'static str,
    pub tags: &'static [&'static str],
    pub accent_bg_hex: u32,
    pub accent_fg_hex: u32,
}

pub const ALL_TOOLS: &[ToolMeta] = &[
    ToolMeta {
        id: ToolId::Subnet,
        name: "子网掩码换算",
        badge_text: "IP",
        summary: "IPv4 网段解析、按主机数反推掩码、CIDR 互转与子网划分/汇总",
        tags: &["CIDR", "RFC 3021", "划分/汇总"],
        accent_bg_hex: 0xEFF6FF,
        accent_fg_hex: 0x1D4ED8,
    },
    ToolMeta {
        id: ToolId::Json,
        name: "JSON 格式化",
        badge_text: "{}",
        summary: "格式化、压缩、行列校验、转义、树形折叠预览与 JSONPath 过滤",
        tags: &["格式化", "树形视图", "JSONPath"],
        accent_bg_hex: 0xECFDF5,
        accent_fg_hex: 0x047857,
    },
    ToolMeta {
        id: ToolId::Timestamp,
        name: "时间戳转换",
        badge_text: "TS",
        summary: "实时时钟快照、秒/毫秒/微秒/纳秒自动识别与多格式多时区互转",
        tags: &["实时时钟", "自动精度", "多时区"],
        accent_bg_hex: 0xFFFBEB,
        accent_fg_hex: 0xB45309,
    },
    ToolMeta {
        id: ToolId::Password,
        name: "随机密码生成",
        badge_text: "PW",
        summary: "固定安全规则与系统加密随机源批量生成，支持逐行与全部复制",
        tags: &["CSPRNG", "排除易混", "批量生成"],
        accent_bg_hex: 0xF5F3FF,
        accent_fg_hex: 0x6D28D9,
    },
    ToolMeta {
        id: ToolId::Base64,
        name: "Base64 加解密",
        badge_text: "64",
        summary: "支持 Standard/URL-Safe 文本编解码，以及本地文件/图片 Data URI 互转",
        tags: &["URL-Safe", "文件/图片", "Data URI"],
        accent_bg_hex: 0xFFF1F2,
        accent_fg_hex: 0xBE123C,
    },
    ToolMeta {
        id: ToolId::FileHash,
        name: "文件哈希计算",
        badge_text: "#",
        summary: "多文件拖拽或选择，大文件单次流式计算 MD5 / SHA-1 / SHA-256 / SHA-512，支持 TSV/CSV 导出",
        tags: &["MD5/SHA", "大文件流式", "批量导出"],
        accent_bg_hex: 0xECFEFF,
        accent_fg_hex: 0x0E7490,
    },
];

pub fn find_tool_meta(id: ToolId) -> &'static ToolMeta {
    ALL_TOOLS
        .iter()
        .find(|meta| meta.id == id)
        .expect("ToolId must exist in ALL_TOOLS")
}

/// 按需构造工具视图实例（由 `AppShell` 在运行期内存中惰性缓存）。
pub fn create_tool_view(id: ToolId, window: &mut Window, cx: &mut App) -> AnyView {
    match id {
        ToolId::Subnet => cx.new(|cx| SubnetView::new(window, cx)).into(),
        ToolId::Json => cx.new(|cx| JsonView::new(window, cx)).into(),
        ToolId::Timestamp => cx.new(|cx| TimestampView::new(window, cx)).into(),
        ToolId::Password => cx.new(|cx| PasswordView::new(window, cx)).into(),
        ToolId::Base64 => cx.new(|cx| Base64View::new(window, cx)).into(),
        ToolId::FileHash => cx.new(|cx| HashView::new(window, cx)).into(),
    }
}

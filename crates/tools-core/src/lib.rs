//! `tools-core` —— 口袋工具箱纯业务计算层（零 UI 依赖）。
//!
//! 所有计算模块均为纯函数与无状态数据结构，可脱离 GPUI 独立进行单元测试。

pub mod base64_tool;
pub mod hash_tool;
pub mod json_tool;
pub mod password;
pub mod subnet;
pub mod timestamp;

use thiserror::Error;

/// 核心领域统一错误类型，直接面向中文 UI 错误横幅展示。
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ToolError {
    #[error("输入参数无效：{0}")]
    InvalidInput(String),

    #[error("语法或格式解析失败（第 {line} 行，第 {column} 列）：{message}")]
    SyntaxError {
        line: usize,
        column: usize,
        message: String,
    },

    #[error("解码结果不是有效的 UTF-8 文本，共 {byte_len} 字节；请改用文件模式保存")]
    NonUtf8Bytes { byte_len: usize },

    #[error("超出安全限制：{0}")]
    LimitExceeded(String),

    #[error("操作已取消")]
    Cancelled,

    #[error("计算失败：{0}")]
    Compute(String),
}

pub type ToolResult<T> = Result<T, ToolError>;

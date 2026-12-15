//! Base64 文本编解码（Standard / URL-Safe / Padding）与文件/图片 Data URI 互转。

use base64::{
    Engine as _,
    alphabet,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
};

use crate::{ToolError, ToolResult};

/// Base64 字符表变体。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Base64Alphabet {
    #[default]
    Standard,
    UrlSafe,
}

/// 文本与文件编解码选项。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Base64Options {
    pub alphabet: Base64Alphabet,
    pub padding: bool,
    pub ignore_whitespace: bool,
}

impl Default for Base64Options {
    fn default() -> Self {
        Self {
            alphabet: Base64Alphabet::Standard,
            padding: true,
            ignore_whitespace: true,
        }
    }
}

/// 文件编码结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedBinary {
    pub raw_base64: String,
    pub data_uri: String,
    pub mime_type: String,
    pub raw_byte_len: usize,
}

/// Base64 / Data URI 解码为二进制文件的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedBinary {
    pub bytes: Vec<u8>,
    pub mime_type: String,
    pub suggested_extension: String,
    pub is_previewable_image: bool,
}

fn build_engine(options: Base64Options) -> GeneralPurpose {
    let alpha = match options.alphabet {
        Base64Alphabet::Standard => alphabet::STANDARD,
        Base64Alphabet::UrlSafe => alphabet::URL_SAFE,
    };
    let config = GeneralPurposeConfig::new()
        .with_encode_padding(options.padding)
        .with_decode_padding_mode(DecodePaddingMode::Indifferent);
    GeneralPurpose::new(&alpha, config)
}

fn clean_input(raw: &str, ignore_whitespace: bool) -> String {
    if ignore_whitespace {
        raw.chars().filter(|c| !c.is_whitespace()).collect()
    } else {
        raw.to_string()
    }
}

fn is_image_mime(mime: &str) -> bool {
    matches!(
        mime,
        "image/png" | "image/jpeg" | "image/gif" | "image/webp" | "image/bmp"
    )
}

fn extension_from_mime(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/bmp" => "bmp",
        "image/svg+xml" => "svg",
        "application/pdf" => "pdf",
        "application/zip" => "zip",
        "application/gzip" => "gz",
        "application/json" => "json",
        "text/plain" | "text/plain;charset=utf-8" => "txt",
        _ => "bin",
    }
}

/// 将 UTF-8 文本编码为 Base64。
pub fn encode_text(input: &str, options: Base64Options) -> String {
    build_engine(options).encode(input.as_bytes())
}

/// 将 Base64 解码为 UTF-8 文本（若字节非合法 UTF-8 返回 `ToolError::NonUtf8Bytes`）。
pub fn decode_text(input: &str, options: Base64Options) -> ToolResult<String> {
    let cleaned = clean_input(input, options.ignore_whitespace);
    if cleaned.is_empty() {
        return Ok(String::new());
    }
    let bytes = build_engine(options)
        .decode(&cleaned)
        .map_err(|e| ToolError::InvalidInput(format!("Base64 格式无效：{e}")))?;

    let byte_len = bytes.len();
    String::from_utf8(bytes).map_err(|_| ToolError::NonUtf8Bytes { byte_len })
}

/// 将原始文件字节编码为纯 Base64 与 Data URI，并自动检测 MIME。
pub fn encode_bytes(bytes: &[u8], options: Base64Options) -> EncodedBinary {
    let raw_base64 = build_engine(options).encode(bytes);
    let mime_type = if let Some(kind) = infer::get(bytes) {
        kind.mime_type().to_string()
    } else if std::str::from_utf8(bytes).is_ok() {
        "text/plain;charset=utf-8".to_string()
    } else {
        "application/octet-stream".to_string()
    };
    let data_uri = format!("data:{mime_type};base64,{raw_base64}");

    EncodedBinary {
        raw_base64,
        data_uri,
        mime_type,
        raw_byte_len: bytes.len(),
    }
}

/// 将纯 Base64 或 `data:<mime>;base64,<payload>` 解码为原始字节并识别文件类型。
pub fn decode_bytes(input: &str, options: Base64Options) -> ToolResult<DecodedBinary> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(ToolError::InvalidInput(
            "请输入 Base64 字符串或 Data URI（data:...;base64,...）".into(),
        ));
    }

    let (header_mime, payload) = if let Some(rest) = trimmed.strip_prefix("data:") {
        if let Some((meta, data)) = rest.split_once(',') {
            let mime = meta
                .split(';')
                .next()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            (mime, data)
        } else {
            return Err(ToolError::InvalidInput(
                "Data URI 格式不完整，缺少逗号分隔符".into(),
            ));
        }
    } else {
        (None, trimmed)
    };

    let cleaned = clean_input(payload, options.ignore_whitespace);
    let bytes = build_engine(options)
        .decode(&cleaned)
        .map_err(|e| ToolError::InvalidInput(format!("Base64 解码失败：{e}")))?;

    let (mime_type, suggested_extension) = if let Some(kind) = infer::get(&bytes) {
        (kind.mime_type().to_string(), kind.extension().to_string())
    } else if let Some(mime) = header_mime {
        let ext = extension_from_mime(&mime).to_string();
        (mime, ext)
    } else if std::str::from_utf8(&bytes).is_ok() {
        ("text/plain".to_string(), "txt".to_string())
    } else {
        ("application/octet-stream".to_string(), "bin".to_string())
    };

    let is_previewable_image = is_image_mime(&mime_type);

    Ok(DecodedBinary {
        bytes,
        mime_type,
        suggested_extension,
        is_previewable_image,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_text_standard_and_url_safe() {
        let opts = Base64Options::default();
        let encoded = encode_text("你好 Pocket Tools!", opts);
        assert_eq!(decode_text(&encoded, opts).unwrap(), "你好 Pocket Tools!");

        let url_opts = Base64Options {
            alphabet: Base64Alphabet::UrlSafe,
            padding: false,
            ignore_whitespace: true,
        };
        let enc_url = encode_text("a?b/c+d=", url_opts);
        assert!(!enc_url.contains('='));
        assert_eq!(decode_text(&enc_url, url_opts).unwrap(), "a?b/c+d=");
    }

    #[test]
    fn test_non_utf8_returns_specific_error() {
        let opts = Base64Options::default();
        let raw = base64::engine::general_purpose::STANDARD.encode([0xFFu8, 0xFE, 0x00]);
        assert!(matches!(
            decode_text(&raw, opts),
            Err(ToolError::NonUtf8Bytes { byte_len: 3 })
        ));
    }

    #[test]
    fn test_png_data_uri_roundtrip() {
        // Minimal PNG magic header bytes
        let png_header: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0];
        let enc = encode_bytes(png_header, Base64Options::default());
        assert_eq!(enc.mime_type, "image/png");
        assert!(enc.data_uri.starts_with("data:image/png;base64,"));

        let dec = decode_bytes(&enc.data_uri, Base64Options::default()).unwrap();
        assert_eq!(dec.bytes, png_header);
        assert_eq!(dec.mime_type, "image/png");
        assert_eq!(dec.suggested_extension, "png");
        assert!(dec.is_previewable_image);
    }
}

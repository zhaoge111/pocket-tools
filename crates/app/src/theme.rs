//! 固定浅色清爽办公风 Design Tokens 与跨平台字体常量。

use gpui_kit::{Hsla, rgb};

pub fn bg_canvas() -> Hsla {
    rgb(0xF6F7F9).into()
}

pub fn bg_surface() -> Hsla {
    rgb(0xFFFFFF).into()
}

pub fn bg_subtle() -> Hsla {
    rgb(0xF1F5F9).into()
}

pub fn border_default() -> Hsla {
    rgb(0xE2E8F0).into()
}

pub fn border_hover() -> Hsla {
    rgb(0x94A3B8).into()
}

pub fn text_primary() -> Hsla {
    rgb(0x0F172A).into()
}

pub fn text_secondary() -> Hsla {
    rgb(0x475569).into()
}

pub fn text_muted() -> Hsla {
    rgb(0x94A3B8).into()
}

pub fn accent_primary() -> Hsla {
    rgb(0x2563EB).into()
}

pub fn accent_soft_bg() -> Hsla {
    rgb(0xEFF6FF).into()
}

pub fn success_bg() -> Hsla {
    rgb(0xF0FDF4).into()
}

pub fn success_border() -> Hsla {
    rgb(0xBBF7D0).into()
}

pub fn success_text() -> Hsla {
    rgb(0x15803D).into()
}

pub fn error_bg() -> Hsla {
    rgb(0xFEF2F2).into()
}

pub fn error_border() -> Hsla {
    rgb(0xFECACA).into()
}

pub fn error_text() -> Hsla {
    rgb(0xDC2626).into()
}

pub fn ui_font_family() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "Microsoft YaHei UI"
    }
    #[cfg(target_os = "macos")]
    {
        "PingFang SC"
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        "Noto Sans CJK SC"
    }
}

pub fn mono_font_family() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "Consolas"
    }
    #[cfg(target_os = "macos")]
    {
        "Menlo"
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        "DejaVu Sans Mono"
    }
}

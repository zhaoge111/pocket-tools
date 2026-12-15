//! 固定安全规则的批量随机密码生成器（基于操作系统 CSPRNG）。
//!
//! 固定不变量：
//! - 长度 `length >= 6`，数量 `count >= 1`
//! - 首字符和末字符均为英文字母（大小写不限）
//! - 中间部分至少包含 1 个大写字母、1 个小写字母、1 个下划线 `_` 和 1 个数字
//! - 所有位置排除易混淆字符：`0`、`O`、`o`、`1`、`I`、`l`
//! - 使用操作系统加密随机源（`getrandom`），采用无偏拒绝采样，不使用伪随机源

use crate::{ToolError, ToolResult};

pub const MIN_PASSWORD_LEN: usize = 6;
pub const MAX_PASSWORD_LEN: usize = 256;
pub const MAX_BATCH_COUNT: usize = 1000;

/// 排除 `O`、`I` 后的 24 个大写字母。
const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
/// 排除 `o`、`l` 后的 24 个小写字母（保留 i 吗？注意排除清单：0, O, o, 1, I, l -> 保留 i，排除 l 和 o，共 24 个）。
const LOWER: &[u8] = b"abcdefghijkmnpqrstuvwxyz";
/// 排除 `0`、`1` 后的 8 个数字。
const DIGIT: &[u8] = b"23456789";
/// 下划线。
const UNDERSCORE: u8 = b'_';
/// 首尾可用字母集合（UPPER + LOWER）。
const LETTERS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnpqrstuvwxyz";
/// 中间位全集（UPPER + LOWER + DIGIT + `_`）。
const MIDDLE_POOL: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnpqrstuvwxyz23456789_";

/// 使用操作系统加密随机源生成 `[0, upper)` 内的无偏随机索引（拒绝采样）。
fn os_random_index(upper: usize) -> ToolResult<usize> {
    debug_assert!(upper > 0);
    let upper_u32 = upper as u32;
    let zone = u32::MAX - (u32::MAX % upper_u32);
    let mut buf = [0u8; 4];
    loop {
        getrandom::fill(&mut buf)
            .map_err(|e| ToolError::Compute(format!("系统加密随机源不可用：{e}")))?;
        let val = u32::from_le_bytes(buf);
        if val < zone {
            return Ok((val % upper_u32) as usize);
        }
    }
}

fn pick_byte(pool: &[u8]) -> ToolResult<u8> {
    let idx = os_random_index(pool.len())?;
    Ok(pool[idx])
}

/// 基于操作系统 CSPRNG 的无偏 Fisher-Yates 洗牌。
fn csprng_shuffle(slice: &mut [u8]) -> ToolResult<()> {
    for i in (1..slice.len()).rev() {
        let j = os_random_index(i + 1)?;
        slice.swap(i, j);
    }
    Ok(())
}

fn generate_one(length: usize) -> ToolResult<String> {
    let first = pick_byte(LETTERS)?;
    let last = pick_byte(LETTERS)?;

    let middle_len = length - 2;
    let mut middle = Vec::with_capacity(middle_len);
    // 强制满足中间 4 类字符不变量
    middle.push(pick_byte(UPPER)?);
    middle.push(pick_byte(LOWER)?);
    middle.push(pick_byte(DIGIT)?);
    middle.push(UNDERSCORE);

    for _ in 4..middle_len {
        middle.push(pick_byte(MIDDLE_POOL)?);
    }
    csprng_shuffle(&mut middle)?;

    let mut out = Vec::with_capacity(length);
    out.push(first);
    out.extend_from_slice(&middle);
    out.push(last);

    String::from_utf8(out).map_err(|e| ToolError::Compute(e.to_string()))
}

/// 按固定规则批量生成 `count` 个长度为 `length` 的随机密码。
pub fn generate_passwords(count: usize, length: usize) -> ToolResult<Vec<String>> {
    if count == 0 {
        return Err(ToolError::InvalidInput("生成数量 n 必须为正整数（≥ 1）".into()));
    }
    if count > MAX_BATCH_COUNT {
        return Err(ToolError::LimitExceeded(format!(
            "单次生成数量不能超过 {MAX_BATCH_COUNT} 个"
        )));
    }
    if length < MIN_PASSWORD_LEN {
        return Err(ToolError::InvalidInput(format!(
            "密码长度 x 必须至少为 {MIN_PASSWORD_LEN} 位（首尾各 1 位字母 + 中间至少 4 类必选字符）"
        )));
    }
    if length > MAX_PASSWORD_LEN {
        return Err(ToolError::LimitExceeded(format!(
            "密码长度 x 不能超过 {MAX_PASSWORD_LEN} 位"
        )));
    }

    let mut list = Vec::with_capacity(count);
    for _ in 0..count {
        list.push(generate_one(length)?);
    }
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_password_invariants_across_batch() {
        const AMBIGUOUS: &[char] = &['0', 'O', 'o', '1', 'I', 'l'];

        for len in [6, 8, 16, 32] {
            let pwds = generate_passwords(50, len).unwrap();
            assert_eq!(pwds.len(), 50);
            for p in pwds {
                assert_eq!(p.len(), len);
                let bytes = p.as_bytes();
                assert!(bytes[0].is_ascii_alphabetic(), "first char not letter: {p}");
                assert!(
                    bytes[len - 1].is_ascii_alphabetic(),
                    "last char not letter: {p}"
                );
                assert!(
                    !p.chars().any(|c| AMBIGUOUS.contains(&c)),
                    "contains ambiguous char: {p}"
                );

                let middle = &p[1..len - 1];
                assert!(middle.chars().any(|c| c.is_ascii_uppercase()), "no upper: {p}");
                assert!(middle.chars().any(|c| c.is_ascii_lowercase()), "no lower: {p}");
                assert!(middle.chars().any(|c| c.is_ascii_digit()), "no digit: {p}");
                assert!(middle.contains('_'), "no underscore: {p}");
            }
        }
    }

    #[test]
    fn test_invalid_inputs() {
        assert!(generate_passwords(0, 16).is_err());
        assert!(generate_passwords(10, 5).is_err());
        assert!(generate_passwords(MAX_BATCH_COUNT + 1, 16).is_err());
    }
}

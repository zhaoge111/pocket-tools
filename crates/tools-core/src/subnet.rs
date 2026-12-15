//! IPv4 子网掩码换算、容量反推、掩码互转、子网划分与 CIDR 汇总。
//!
//! 计算语义遵循 RFC 3021（`/31` 为点对点 2 可用主机、`/32` 为单主机，均无广播地址）。

use std::net::Ipv4Addr;

use crate::{ToolError, ToolResult};

/// 单个 IPv4 网段的完整解析结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubnetInfo {
    pub input_ip: Ipv4Addr,
    pub prefix: u8,
    pub network: Ipv4Addr,
    pub mask: Ipv4Addr,
    pub wildcard: Ipv4Addr,
    pub broadcast: Option<Ipv4Addr>,
    pub first_usable: Ipv4Addr,
    pub last_usable: Ipv4Addr,
    pub total_addresses: u64,
    pub usable_hosts: u64,
    pub is_private: bool,
    pub ip_binary: String,
    pub mask_binary: String,
    pub network_binary: String,
}

impl SubnetInfo {
    /// 标准化网段表示（例如 `192.168.1.0/24`）。
    pub fn cidr_string(&self) -> String {
        format!("{}/{}", self.network, self.prefix)
    }

    /// 可用地址范围展示文本。
    pub fn usable_range_string(&self) -> String {
        if self.first_usable == self.last_usable {
            self.first_usable.to_string()
        } else {
            format!("{} - {}", self.first_usable, self.last_usable)
        }
    }
}

/// 掩码互转结果（CIDR <-> 点分十进制）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaskInfo {
    pub prefix: u8,
    pub mask: Ipv4Addr,
    pub wildcard: Ipv4Addr,
    pub mask_binary: String,
    pub total_addresses: u64,
    pub usable_hosts: u64,
    pub reserved_addresses: u64,
}

/// 子网划分方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitBy {
    /// 按目标前缀长度划分（例如 `/24` -> `/26`）
    TargetPrefix(u8),
    /// 按期望子网数量划分（自动向上取 2 的幂）
    SubnetCount(u32),
}

/// 汇总结果（无损聚合后的最小 CIDR 列表 + 最小包围单网段）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummarizeResult {
    pub aggregated: Vec<SubnetInfo>,
    pub supernet: Option<SubnetInfo>,
}

/// 将前缀长度 `0..=32` 转为 32 位掩码整数。
fn prefix_to_mask_u32(prefix: u8) -> u32 {
    if prefix == 0 {
        0
    } else {
        u32::MAX << (32 - prefix)
    }
}

/// 校验并转换点分十进制掩码为前缀长度 `0..=32`。
fn dotted_mask_to_prefix(mask: Ipv4Addr) -> ToolResult<u8> {
    let bits = u32::from(mask);
    let inv = !bits;
    if inv.wrapping_add(1) & inv != 0 {
        return Err(ToolError::InvalidInput(format!(
            "子网掩码 {mask} 不是连续的二进制 1 序列，请使用如 255.255.255.0 的标准掩码"
        )));
    }
    Ok(bits.leading_ones() as u8)
}

/// 将 IPv4 格式化为点分 32 位二进制字符串。
pub fn format_ipv4_binary(ip: Ipv4Addr) -> String {
    let [a, b, c, d] = ip.octets();
    format!("{a:08b}.{b:08b}.{c:08b}.{d:08b}")
}

fn build_mask_info(prefix: u8) -> MaskInfo {
    let mask_u32 = prefix_to_mask_u32(prefix);
    let mask = Ipv4Addr::from(mask_u32);
    let wildcard = Ipv4Addr::from(!mask_u32);
    let total_addresses = 1u64 << (32 - prefix);
    let (usable_hosts, reserved_addresses) = match prefix {
        32 => (1, 0),
        31 => (2, 0),
        _ => (total_addresses - 2, 2),
    };

    MaskInfo {
        prefix,
        mask,
        wildcard,
        mask_binary: format_ipv4_binary(mask),
        total_addresses,
        usable_hosts,
        reserved_addresses,
    }
}

fn build_subnet_info(input_ip: Ipv4Addr, prefix: u8) -> SubnetInfo {
    let mask_u32 = prefix_to_mask_u32(prefix);
    let ip_u32 = u32::from(input_ip);
    let network_u32 = ip_u32 & mask_u32;
    let broadcast_u32 = network_u32 | !mask_u32;

    let network = Ipv4Addr::from(network_u32);
    let mask = Ipv4Addr::from(mask_u32);
    let wildcard = Ipv4Addr::from(!mask_u32);
    let total_addresses = 1u64 << (32 - prefix);

    let (broadcast, first_usable, last_usable, usable_hosts) = match prefix {
        32 => (None, network, network, 1),
        31 => (
            None,
            Ipv4Addr::from(network_u32),
            Ipv4Addr::from(broadcast_u32),
            2,
        ),
        _ => (
            Some(Ipv4Addr::from(broadcast_u32)),
            Ipv4Addr::from(network_u32 + 1),
            Ipv4Addr::from(broadcast_u32 - 1),
            total_addresses - 2,
        ),
    };

    SubnetInfo {
        input_ip,
        prefix,
        network,
        mask,
        wildcard,
        broadcast,
        first_usable,
        last_usable,
        total_addresses,
        usable_hosts,
        is_private: network.is_private(),
        ip_binary: format_ipv4_binary(input_ip),
        mask_binary: format_ipv4_binary(mask),
        network_binary: format_ipv4_binary(network),
    }
}

fn parse_prefix_str(raw: &str) -> ToolResult<u8> {
    let trimmed = raw.trim().trim_start_matches('/');
    let prefix: u8 = trimmed.parse().map_err(|_| {
        ToolError::InvalidInput(format!("无效的 CIDR 前缀 \"{raw}\"，请输入 0 到 32 之间的整数"))
    })?;
    if prefix > 32 {
        return Err(ToolError::InvalidInput(format!(
            "CIDR 前缀 /{prefix} 超出范围，IPv4 前缀必须在 0 到 32 之间"
        )));
    }
    Ok(prefix)
}

/// 解析 `192.168.1.2/24` 或 `192.168.1.2 255.255.255.0`。
pub fn parse_subnet_info(input: &str) -> ToolResult<SubnetInfo> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(ToolError::InvalidInput(
            "请输入网段，例如 192.168.1.2/24 或 192.168.1.2 255.255.255.0".into(),
        ));
    }

    if let Some((ip_part, mask_part)) = trimmed.split_once('/') {
        let ip: Ipv4Addr = ip_part.trim().parse().map_err(|_| {
            ToolError::InvalidInput(format!("IPv4 地址 \"{}\" 格式不正确", ip_part.trim()))
        })?;
        let mask_str = mask_part.trim();
        let prefix = if mask_str.contains('.') {
            let mask: Ipv4Addr = mask_str.parse().map_err(|_| {
                ToolError::InvalidInput(format!("子网掩码 \"{mask_str}\" 格式不正确"))
            })?;
            dotted_mask_to_prefix(mask)?
        } else {
            parse_prefix_str(mask_str)?
        };
        return Ok(build_subnet_info(ip, prefix));
    }

    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.len() == 2 {
        let ip: Ipv4Addr = parts[0].parse().map_err(|_| {
            ToolError::InvalidInput(format!("IPv4 地址 \"{}\" 格式不正确", parts[0]))
        })?;
        let prefix = if parts[1].contains('.') {
            let mask: Ipv4Addr = parts[1].parse().map_err(|_| {
                ToolError::InvalidInput(format!("子网掩码 \"{}\" 格式不正确", parts[1]))
            })?;
            dotted_mask_to_prefix(mask)?
        } else {
            parse_prefix_str(parts[1])?
        };
        return Ok(build_subnet_info(ip, prefix));
    }

    Err(ToolError::InvalidInput(
        "无法识别网段格式，请使用 192.168.1.2/24 或 192.168.1.2 255.255.255.0".into(),
    ))
}

/// 根据所需可用主机数反推最小标准 IPv4 子网掩码。
///
/// 扣除网络地址与广播地址，因此 1–2 台主机返回 `/30`，3–6 台返回 `/29`，依此类推。
pub fn mask_for_host_capacity(required_hosts: u64) -> ToolResult<MaskInfo> {
    const MAX_USABLE_STANDARD: u64 = (1u64 << 32) - 2;
    if required_hosts == 0 {
        return Err(ToolError::InvalidInput("所需主机数必须为正整数（≥ 1）".into()));
    }
    if required_hosts > MAX_USABLE_STANDARD {
        return Err(ToolError::InvalidInput(format!(
            "所需主机数 {required_hosts} 超过 IPv4 最大可用主机数 {MAX_USABLE_STANDARD}"
        )));
    }

    // 至少需要 required_hosts + 2 个总地址（包含网络地址和广播地址）
    let needed_total = required_hosts + 2;
    let host_bits = (64 - (needed_total - 1).leading_zeros()) as u8;
    let host_bits = host_bits.max(2); // 最小标准子网为 /30（4 地址，2 可用）
    let prefix = 32 - host_bits;
    Ok(build_mask_info(prefix))
}

/// 解析裸前缀（`24` / `/24`）或点分掩码（`255.255.255.0`）并校验连续性。
pub fn parse_mask(input: &str) -> ToolResult<MaskInfo> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(ToolError::InvalidInput(
            "请输入 CIDR 前缀（如 24 或 /24）或点分掩码（如 255.255.255.0）".into(),
        ));
    }

    let prefix = if trimmed.contains('.') {
        let mask: Ipv4Addr = trimmed.parse().map_err(|_| {
            ToolError::InvalidInput(format!("点分掩码 \"{trimmed}\" 格式不正确"))
        })?;
        dotted_mask_to_prefix(mask)?
    } else {
        parse_prefix_str(trimmed)?
    };

    Ok(build_mask_info(prefix))
}

/// 将父网段划分为多个等长子网（内置安全条目数上限）。
pub fn split_subnet(parent_cidr: &str, by: SplitBy, max_items: usize) -> ToolResult<Vec<SubnetInfo>> {
    let parent = parse_subnet_info(parent_cidr)?;
    let target_prefix = match by {
        SplitBy::TargetPrefix(p) => {
            if p > 32 {
                return Err(ToolError::InvalidInput(format!(
                    "目标前缀 /{p} 超出范围（0..=32）"
                )));
            }
            if p < parent.prefix {
                return Err(ToolError::InvalidInput(format!(
                    "目标前缀 /{p} 不能小于父网段前缀 /{}",
                    parent.prefix
                )));
            }
            p
        }
        SplitBy::SubnetCount(count) => {
            if count == 0 {
                return Err(ToolError::InvalidInput("子网数量必须为正整数（≥ 1）".into()));
            }
            let extra_bits = if count == 1 {
                0
            } else {
                ((count - 1).ilog2() + 1) as u8
            };
            let target = parent.prefix.saturating_add(extra_bits);
            if target > 32 {
                return Err(ToolError::InvalidInput(format!(
                    "父网段 /{} 无法划分为 {count} 个子网（需要 /{target}，超出 /32）",
                    parent.prefix
                )));
            }
            target
        }
    };

    let diff = target_prefix - parent.prefix;
    let total_subnets: u64 = 1u64 << diff;
    if total_subnets > max_items as u64 {
        return Err(ToolError::LimitExceeded(format!(
            "此次划分将产生 {total_subnets} 个子网，超过界面安全展示上限 {max_items}，请缩小划分粒度"
        )));
    }

    let step: u64 = 1u64 << (32 - target_prefix);
    let base: u64 = u32::from(parent.network) as u64;
    let mut results = Vec::with_capacity(total_subnets as usize);

    for i in 0..total_subnets {
        let net_ip = Ipv4Addr::from((base + i * step) as u32);
        results.push(build_subnet_info(net_ip, target_prefix));
    }

    Ok(results)
}

/// 将多行 CIDR、IP+掩码或单个 IP 合并汇总为最小无损网段集合。
pub fn summarize_cidrs(lines: &[&str]) -> ToolResult<SummarizeResult> {
    let mut ranges: Vec<(u64, u64)> = Vec::new();

    for (idx, raw_line) in lines.iter().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let info = if let Ok(ip) = line.parse::<Ipv4Addr>() {
            build_subnet_info(ip, 32)
        } else {
            parse_subnet_info(line).map_err(|e| {
                ToolError::InvalidInput(format!("第 {} 行 \"{line}\" 解析失败：{e}", idx + 1))
            })?
        };
        let start = u32::from(info.network) as u64;
        let end = start + info.total_addresses - 1;
        ranges.push((start, end));
    }

    if ranges.is_empty() {
        return Err(ToolError::InvalidInput(
            "请至少输入一行有效的 IPv4 地址或 CIDR 网段".into(),
        ));
    }

    // 排序并合并重叠或相邻的闭区间
    ranges.sort_unstable();
    let mut merged: Vec<(u64, u64)> = Vec::with_capacity(ranges.len());
    for (start, end) in ranges {
        if let Some(last) = merged.last_mut() {
            if start <= last.1 + 1 {
                if end > last.1 {
                    last.1 = end;
                }
                continue;
            }
        }
        merged.push((start, end));
    }

    // 将每个连续闭区间拆分为最少的对齐 CIDR 块
    let mut aggregated = Vec::new();
    for &(mut cur, end) in &merged {
        while cur <= end {
            let max_align_bits = if cur == 0 {
                32
            } else {
                (cur as u32).trailing_zeros()
            };
            let remaining = end - cur + 1;
            let max_size_bits = 63 - remaining.leading_zeros();
            let host_bits = max_align_bits.min(max_size_bits) as u8;
            let prefix = 32 - host_bits;
            aggregated.push(build_subnet_info(Ipv4Addr::from(cur as u32), prefix));
            cur += 1u64 << host_bits;
        }
    }

    // 计算最小包围单 CIDR（Supernet）
    let min_start = merged.first().unwrap().0 as u32;
    let max_end = merged.last().unwrap().1 as u32;
    let diff = min_start ^ max_end;
    let super_prefix = diff.leading_zeros() as u8;
    let supernet = Some(build_subnet_info(Ipv4Addr::from(min_start), super_prefix));

    Ok(SummarizeResult {
        aggregated,
        supernet,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_subnet_info_standard_and_dotted() {
        let a = parse_subnet_info("192.168.1.2/24").unwrap();
        let b = parse_subnet_info("192.168.1.2 255.255.255.0").unwrap();
        assert_eq!(a, b);
        assert_eq!(a.network, Ipv4Addr::new(192, 168, 1, 0));
        assert_eq!(a.broadcast, Some(Ipv4Addr::new(192, 168, 1, 255)));
        assert_eq!(a.first_usable, Ipv4Addr::new(192, 168, 1, 1));
        assert_eq!(a.last_usable, Ipv4Addr::new(192, 168, 1, 254));
        assert_eq!(a.total_addresses, 256);
        assert_eq!(a.usable_hosts, 254);
        assert_eq!(a.wildcard, Ipv4Addr::new(0, 0, 0, 255));
        assert!(a.is_private);
    }

    #[test]
    fn test_rfc3021_31_and_32() {
        let p31 = parse_subnet_info("10.0.0.1/31").unwrap();
        assert_eq!(p31.broadcast, None);
        assert_eq!(p31.usable_hosts, 2);
        assert_eq!(p31.first_usable, Ipv4Addr::new(10, 0, 0, 0));
        assert_eq!(p31.last_usable, Ipv4Addr::new(10, 0, 0, 1));

        let p32 = parse_subnet_info("10.0.0.5/32").unwrap();
        assert_eq!(p32.broadcast, None);
        assert_eq!(p32.usable_hosts, 1);
        assert_eq!(p32.first_usable, Ipv4Addr::new(10, 0, 0, 5));
        assert_eq!(p32.last_usable, Ipv4Addr::new(10, 0, 0, 5));
    }

    #[test]
    fn test_capacity_semantics() {
        assert_eq!(mask_for_host_capacity(1).unwrap().prefix, 30);
        assert_eq!(mask_for_host_capacity(2).unwrap().prefix, 30);
        assert_eq!(mask_for_host_capacity(3).unwrap().prefix, 29);
        assert_eq!(mask_for_host_capacity(6).unwrap().prefix, 29);
        assert_eq!(mask_for_host_capacity(50).unwrap().prefix, 26);
        assert!(mask_for_host_capacity(0).is_err());
    }

    #[test]
    fn test_mask_validation() {
        let m = parse_mask("255.255.255.192").unwrap();
        assert_eq!(m.prefix, 26);
        assert_eq!(m.usable_hosts, 62);
        assert_eq!(m.reserved_addresses, 2);
        assert!(parse_mask("255.0.255.0").is_err());
        assert!(parse_mask("/33").is_err());
    }

    #[test]
    fn test_split_and_summarize() {
        let parts = split_subnet("192.168.1.0/24", SplitBy::SubnetCount(4), 1024).unwrap();
        assert_eq!(parts.len(), 4);
        assert_eq!(parts[0].cidr_string(), "192.168.1.0/26");
        assert_eq!(parts[3].cidr_string(), "192.168.1.192/26");

        let sum = summarize_cidrs(&[
            "192.168.1.0/26",
            "192.168.1.64/26",
            "192.168.1.128/26",
            "192.168.1.192/26",
        ])
        .unwrap();
        assert_eq!(sum.aggregated.len(), 1);
        assert_eq!(sum.aggregated[0].cidr_string(), "192.168.1.0/24");
        assert_eq!(sum.supernet.unwrap().cidr_string(), "192.168.1.0/24");
    }
}

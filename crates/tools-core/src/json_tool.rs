//! JSON 格式化、压缩、校验、转义/去转义、Key 排序、树形模型与 JSONPath 过滤。

use std::collections::HashSet;

use serde::Serialize;
use serde_json::{Map, Value, ser::PrettyFormatter};
use serde_json_path::JsonPath;

use crate::{ToolError, ToolResult};

/// 缩进风格。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IndentStyle {
    #[default]
    Spaces2,
    Spaces4,
    Tab,
}

impl IndentStyle {
    fn as_bytes(self) -> &'static [u8] {
        match self {
            Self::Spaces2 => b"  ",
            Self::Spaces4 => b"    ",
            Self::Tab => b"\t",
        }
    }
}

/// 格式化配置。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FormatOptions {
    pub indent: IndentStyle,
    pub sort_keys: bool,
}

/// 树形视图节点的类型。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsonNodeKind {
    Object { len: usize },
    Array { len: usize },
    String,
    Number,
    Bool,
    Null,
}

/// 扁平化后的可渲染树节点（便于 GPUI 虚拟滚动列表渲染大 JSON）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlatJsonNode {
    pub path: String,
    pub depth: usize,
    pub key: Option<String>,
    pub kind: JsonNodeKind,
    pub preview: String,
    pub expandable: bool,
    pub expanded: bool,
}

fn parse_json_value(input: &str) -> ToolResult<Value> {
    if input.trim().is_empty() {
        return Err(ToolError::InvalidInput("请输入 JSON 文本".into()));
    }
    serde_json::from_str(input).map_err(|err| ToolError::SyntaxError {
        line: err.line(),
        column: err.column(),
        message: err.to_string(),
    })
}

fn sort_value_keys(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut entries: Vec<(String, Value)> = map
                .into_iter()
                .map(|(k, v)| (k, sort_value_keys(v)))
                .collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            let mut sorted = Map::with_capacity(entries.len());
            for (k, v) in entries {
                sorted.insert(k, v);
            }
            Value::Object(sorted)
        }
        Value::Array(items) => Value::Array(items.into_iter().map(sort_value_keys).collect()),
        other => other,
    }
}

fn serialize_pretty(value: &Value, indent: IndentStyle) -> ToolResult<String> {
    let mut buf = Vec::new();
    let formatter = PrettyFormatter::with_indent(indent.as_bytes());
    let mut serializer = serde_json::Serializer::with_formatter(&mut buf, formatter);
    value
        .serialize(&mut serializer)
        .map_err(|e| ToolError::Compute(e.to_string()))?;
    String::from_utf8(buf).map_err(|e| ToolError::Compute(e.to_string()))
}

/// 格式化 JSON（默认保留原始字段顺序，开启 `sort_keys` 时递归排序）。
pub fn format_json(input: &str, options: FormatOptions) -> ToolResult<String> {
    let mut value = parse_json_value(input)?;
    if options.sort_keys {
        value = sort_value_keys(value);
    }
    serialize_pretty(&value, options.indent)
}

/// 压缩为单行紧凑 JSON。
pub fn minify_json(input: &str, sort_keys: bool) -> ToolResult<String> {
    let mut value = parse_json_value(input)?;
    if sort_keys {
        value = sort_value_keys(value);
    }
    serde_json::to_string(&value).map_err(|e| ToolError::Compute(e.to_string()))
}

/// 将文本转义为 JSON 字符串字面量内容（不含最外层双引号，便于嵌入 JSON 字段）。
pub fn escape_json_string(input: &str) -> String {
    let quoted = serde_json::to_string(input).unwrap_or_default();
    quoted
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(&quoted)
        .to_string()
}

/// 去除 JSON 字符串转义（兼容带双引号与不带双引号的转义文本）。
pub fn unescape_json_string(input: &str) -> ToolResult<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let wrapped = if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        trimmed.to_string()
    } else {
        format!("\"{trimmed}\"")
    };
    serde_json::from_str::<String>(&wrapped).map_err(|err| ToolError::SyntaxError {
        line: err.line(),
        column: err.column(),
        message: format!("转义序列解析失败：{err}"),
    })
}

/// 按 JSONPath（以 `$` 开头）或普通关键词过滤 JSON，返回格式化匹配结果。
pub fn query_json(input: &str, query: &str) -> ToolResult<String> {
    let value = parse_json_value(input)?;
    let q = query.trim();
    if q.is_empty() {
        return serialize_pretty(&value, IndentStyle::Spaces2);
    }

    if q.starts_with('$') {
        let path = JsonPath::parse(q)
            .map_err(|e| ToolError::InvalidInput(format!("JSONPath 语法错误：{e}")))?;
        let matches: Vec<&Value> = path.query(&value).all();
        let output = match matches.len() {
            0 => Value::Array(Vec::new()),
            1 => matches[0].clone(),
            _ => Value::Array(matches.into_iter().cloned().collect()),
        };
        return serialize_pretty(&output, IndentStyle::Spaces2);
    }

    let needle = q.to_lowercase();
    let mut matched = Map::new();
    collect_keyword_matches(&value, "$", None, &needle, &mut matched);
    serialize_pretty(&Value::Object(matched), IndentStyle::Spaces2)
}

fn collect_keyword_matches(
    value: &Value,
    path: &str,
    key: Option<&str>,
    needle: &str,
    out: &mut Map<String, Value>,
) {
    let key_hit = key.is_some_and(|k| k.to_lowercase().contains(needle));
    match value {
        Value::Object(map) => {
            if key_hit {
                out.insert(path.to_string(), value.clone());
            }
            for (k, v) in map {
                let child_path = format_child_path(path, k);
                collect_keyword_matches(v, &child_path, Some(k), needle, out);
            }
        }
        Value::Array(items) => {
            if key_hit {
                out.insert(path.to_string(), value.clone());
            }
            for (idx, item) in items.iter().enumerate() {
                let child_path = format!("{path}[{idx}]");
                collect_keyword_matches(item, &child_path, None, needle, out);
            }
        }
        primitive => {
            let val_text = primitive_preview(primitive).to_lowercase();
            if key_hit || val_text.contains(needle) {
                out.insert(path.to_string(), primitive.clone());
            }
        }
    }
}

fn format_child_path(parent: &str, key: &str) -> String {
    let is_ident = !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_');
    if is_ident {
        format!("{parent}.{key}")
    } else {
        format!("{parent}[{}]", serde_json::to_string(key).unwrap_or_default())
    }
}

fn primitive_preview(value: &Value) -> String {
    match value {
        Value::String(s) => format!("\"{s}\""),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".into(),
        Value::Object(map) => format!("{{ {} 项 }}", map.len()),
        Value::Array(arr) => format!("[ {} 项 ]", arr.len()),
    }
}

fn node_matches_filter(value: &Value, key: Option<&str>, needle: &str) -> bool {
    if key.is_some_and(|k| k.to_lowercase().contains(needle)) {
        return true;
    }
    match value {
        Value::Object(map) => map
            .iter()
            .any(|(k, v)| node_matches_filter(v, Some(k), needle)),
        Value::Array(items) => items.iter().any(|v| node_matches_filter(v, None, needle)),
        primitive => primitive_preview(primitive).to_lowercase().contains(needle),
    }
}

/// 收集所有可展开容器路径（供 UI「全部展开」使用）。
pub fn collect_all_container_paths(input: &str) -> ToolResult<HashSet<String>> {
    let value = parse_json_value(input)?;
    let mut set = HashSet::new();
    fn walk(v: &Value, path: &str, set: &mut HashSet<String>) {
        match v {
            Value::Object(map) => {
                set.insert(path.to_string());
                for (k, child) in map {
                    walk(child, &format_child_path(path, k), set);
                }
            }
            Value::Array(items) => {
                set.insert(path.to_string());
                for (idx, child) in items.iter().enumerate() {
                    walk(child, &format!("{path}[{idx}]"), set);
                }
            }
            _ => {}
        }
    }
    walk(&value, "$", &mut set);
    Ok(set)
}

/// 将 JSON 文档构建为扁平可见树节点列表（过滤关键词时自动展开命中分支）。
pub fn build_flat_tree(
    input: &str,
    expanded_paths: &HashSet<String>,
    keyword_filter: Option<&str>,
) -> ToolResult<Vec<FlatJsonNode>> {
    let value = parse_json_value(input)?;
    let filter_needle = keyword_filter
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);

    let mut nodes = Vec::new();
    build_flat_tree_rec(
        &value,
        "$".to_string(),
        0,
        None,
        expanded_paths,
        filter_needle.as_deref(),
        &mut nodes,
    );
    Ok(nodes)
}

fn build_flat_tree_rec(
    value: &Value,
    path: String,
    depth: usize,
    key: Option<String>,
    expanded_paths: &HashSet<String>,
    filter: Option<&str>,
    out: &mut Vec<FlatJsonNode>,
) {
    if let Some(needle) = filter {
        if !node_matches_filter(value, key.as_deref(), needle) {
            return;
        }
    }

    let (kind, expandable) = match value {
        Value::Object(map) => (JsonNodeKind::Object { len: map.len() }, !map.is_empty()),
        Value::Array(arr) => (JsonNodeKind::Array { len: arr.len() }, !arr.is_empty()),
        Value::String(_) => (JsonNodeKind::String, false),
        Value::Number(_) => (JsonNodeKind::Number, false),
        Value::Bool(_) => (JsonNodeKind::Bool, false),
        Value::Null => (JsonNodeKind::Null, false),
    };

    // 当存在关键词过滤时自动展开命中祖先；否则遵循用户展开状态
    let expanded = expandable && (filter.is_some() || expanded_paths.contains(&path));
    let preview = primitive_preview(value);

    out.push(FlatJsonNode {
        path: path.clone(),
        depth,
        key,
        kind,
        preview,
        expandable,
        expanded,
    });

    if !expanded {
        return;
    }

    match value {
        Value::Object(map) => {
            for (k, v) in map {
                let child_path = format_child_path(&path, k);
                build_flat_tree_rec(
                    v,
                    child_path,
                    depth + 1,
                    Some(k.clone()),
                    expanded_paths,
                    filter,
                    out,
                );
            }
        }
        Value::Array(items) => {
            for (idx, item) in items.iter().enumerate() {
                let child_path = format!("{path}[{idx}]");
                build_flat_tree_rec(
                    item,
                    child_path,
                    depth + 1,
                    Some(format!("[{idx}]")),
                    expanded_paths,
                    filter,
                    out,
                );
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_preserves_order_and_sorts_when_requested() {
        let src = r#"{"b":1,"a":{"z":2,"c":3}}"#;
        let preserved = format_json(src, FormatOptions::default()).unwrap();
        assert!(preserved.find("\"b\"").unwrap() < preserved.find("\"a\"").unwrap());

        let sorted = format_json(
            src,
            FormatOptions {
                indent: IndentStyle::Spaces2,
                sort_keys: true,
            },
        )
        .unwrap();
        assert!(sorted.find("\"a\"").unwrap() < sorted.find("\"b\"").unwrap());
        assert!(sorted.find("\"c\"").unwrap() < sorted.find("\"z\"").unwrap());
    }

    #[test]
    fn test_syntax_error_reports_line_column() {
        let err = format_json("{\n  \"a\": \n}", FormatOptions::default()).unwrap_err();
        match err {
            ToolError::SyntaxError { line, .. } => assert_eq!(line, 3),
            other => panic!("unexpected error: {other:?}"),
        }
    }

    #[test]
    fn test_escape_unescape_roundtrip() {
        let raw = "hello \"world\"\nline2";
        let escaped = escape_json_string(raw);
        assert_eq!(escaped, r#"hello \"world\"\nline2"#);
        assert_eq!(unescape_json_string(&escaped).unwrap(), raw);
    }

    #[test]
    fn test_jsonpath_and_flat_tree() {
        let src = r#"{"users":[{"name":"Alice","age":30},{"name":"Bob","age":25}]}"#;
        let res = query_json(src, "$.users[*].name").unwrap();
        assert!(res.contains("Alice") && res.contains("Bob"));

        let mut expanded = HashSet::new();
        expanded.insert("$".into());
        let nodes = build_flat_tree(src, &expanded, None).unwrap();
        assert_eq!(nodes.len(), 2); // $ and $.users

        let filtered = build_flat_tree(src, &HashSet::new(), Some("bob")).unwrap();
        assert!(filtered.iter().any(|n| n.preview.contains("Bob")));
    }
}

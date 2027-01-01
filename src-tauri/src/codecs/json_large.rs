use serde::Serialize;
use serde_json::ser::{PrettyFormatter, Serializer};
use serde_json::{Map, Value};

use crate::codecs::CodecTransformResponse;
use crate::error::{AppError, AppResult, ErrorCode};

fn sort_json_keys(val: Value) -> Value {
    match val {
        Value::Object(map) => {
            let mut entries: Vec<(String, Value)> = map.into_iter().collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            let mut sorted = Map::with_capacity(entries.len());
            for (k, v) in entries {
                sorted.insert(k, sort_json_keys(v));
            }
            Value::Object(sorted)
        }
        Value::Array(arr) => Value::Array(arr.into_iter().map(sort_json_keys).collect()),
        other => other,
    }
}

fn parse_safe_json(input: &str) -> AppResult<Value> {
    serde_json::from_str::<Value>(input).map_err(|err| {
        // Strictly omit raw input snippets from parse errors to avoid secret leakage.
        AppError::new(
            ErrorCode::Internal,
            format!("Invalid JSON at line {}, col {}", err.line(), err.column()),
        )
    })
}

fn format_with_indent(val: &Value, indent: usize) -> AppResult<String> {
    let indent_bytes = if indent == 4 { b"    ".as_slice() } else { b"  ".as_slice() };
    let formatter = PrettyFormatter::with_indent(indent_bytes);
    let mut buf = Vec::new();
    let mut ser = Serializer::with_formatter(&mut buf, formatter);
    val.serialize(&mut ser)
        .map_err(|_| AppError::new(ErrorCode::Internal, "JSON 序列化失败"))?;
    String::from_utf8(buf).map_err(|_| AppError::new(ErrorCode::Internal, "JSON UTF-8 编码异常"))
}

fn unescape_json_str(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.starts_with('"') && trimmed.ends_with('"') {
        if let Ok(Value::String(inner)) = serde_json::from_str::<Value>(trimmed) {
            return inner;
        }
    }
    let wrapped = format!("\"{}\"", trimmed.replace('"', "\\\""));
    if let Ok(Value::String(inner)) = serde_json::from_str::<Value>(&wrapped) {
        return inner;
    }
    trimmed
        .replace("\\\"", "\"")
        .replace("\\\\", "\\")
        .replace("\\n", "\n")
        .replace("\\r", "\r")
        .replace("\\t", "\t")
}

fn unicode_to_zh(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 5 < chars.len() && (chars[i + 1] == 'u' || chars[i + 1] == 'U') {
            let hex_str: String = chars[i + 2..i + 6].iter().collect();
            if let Ok(code) = u32::from_str_radix(&hex_str, 16) {
                if (0xD800..=0xDBFF).contains(&code)
                    && i + 11 < chars.len()
                    && chars[i + 6] == '\\'
                    && (chars[i + 7] == 'u' || chars[i + 7] == 'U')
                {
                    let low_hex: String = chars[i + 8..i + 12].iter().collect();
                    if let Ok(low) = u32::from_str_radix(&low_hex, 16) {
                        if (0xDC00..=0xDFFF).contains(&low) {
                            let cp = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                            if let Some(ch) = char::from_u32(cp) {
                                out.push(ch);
                                i += 12;
                                continue;
                            }
                        }
                    }
                } else if let Some(ch) = char::from_u32(code) {
                    out.push(ch);
                    i += 6;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub fn handle(action: &str, payload: &str, options: &Value) -> AppResult<CodecTransformResponse> {
    let indent = match options.get("indent").and_then(|v| {
        v.as_str()
            .and_then(|s| s.parse::<usize>().ok())
            .or_else(|| v.as_u64().map(|n| n as usize))
    }) {
        Some(4) => 4,
        _ => 2,
    };
    let sort_keys = options
        .get("sortKeys")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    match action {
        "format" => {
            let mut val = parse_safe_json(payload)?;
            if sort_keys {
                val = sort_json_keys(val);
            }
            let output = format_with_indent(&val, indent)?;
            Ok(CodecTransformResponse::new(output, Some("json"), false))
        }
        "minify" => {
            let mut val = parse_safe_json(payload)?;
            if sort_keys {
                val = sort_json_keys(val);
            }
            let output = serde_json::to_string(&val)
                .map_err(|_| AppError::new(ErrorCode::Internal, "JSON 压缩失败"))?;
            Ok(CodecTransformResponse::new(output, Some("json"), false))
        }
        "unescape" => {
            let output = unescape_json_str(payload);
            let is_json = serde_json::from_str::<Value>(&output).is_ok();
            Ok(CodecTransformResponse::new(
                output,
                Some(if is_json { "json" } else { "text" }),
                true,
            ))
        }
        "escape" => {
            let output = serde_json::to_string(payload)
                .map_err(|_| AppError::new(ErrorCode::Internal, "JSON 转义失败"))?;
            Ok(CodecTransformResponse::new(output, Some("text"), false))
        }
        "unicodeToZh" => {
            let output = unicode_to_zh(payload);
            let is_json = serde_json::from_str::<Value>(&output).is_ok();
            Ok(CodecTransformResponse::new(
                output,
                Some(if is_json { "json" } else { "text" }),
                is_json,
            ))
        }
        _ => Err(AppError::new(
            ErrorCode::Internal,
            format!("Unsupported json action: {action}"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_sort_and_safe_error() {
        let out = handle(
            "format",
            r#"{"z":1,"a":2}"#,
            &serde_json::json!({ "indent": "2", "sortKeys": true }),
        )
        .unwrap();
        assert!(out.output.find("\"a\"").unwrap() < out.output.find("\"z\"").unwrap());

        let err = handle("format", r#"{"secret":"SUPER_SECRET_TOKEN""#, &Value::Null).unwrap_err();
        assert!(err.message.contains("Invalid JSON at line"));
        assert!(!err.message.contains("SUPER_SECRET_TOKEN"));
    }

    #[test]
    fn unescape_and_unicode_to_zh() {
        let esc = r#""{\"name\":\"\\u79d8\\u94f6\"}""#;
        let step1 = handle("unescape", esc, &Value::Null).unwrap();
        assert!(step1.can_chain);
        let step2 = handle("unicodeToZh", &step1.output, &Value::Null).unwrap();
        assert_eq!(step2.output, r#"{"name":"秘银"}"#);
    }
}

use serde_json::{Map, Number, Value};

use crate::codecs::CodecTransformResponse;
use crate::error::{AppError, AppResult, ErrorCode};

const MAX_PHP_DEPTH: usize = 64;

struct PhpParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> PhpParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.trim().as_bytes(),
            pos: 0,
        }
    }

    fn err(&self, pos: usize) -> AppError {
        // Never leak raw payload bytes in parse error messages.
        AppError::new(
            ErrorCode::Internal,
            format!("Invalid PHP serialize syntax at byte offset {pos}"),
        )
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn expect_byte(&mut self, expected: u8) -> AppResult<()> {
        if self.peek() == Some(expected) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.err(self.pos))
        }
    }

    fn read_until(&mut self, delim: u8) -> AppResult<&'a [u8]> {
        let start = self.pos;
        let rel = self.bytes[start..]
            .iter()
            .position(|&b| b == delim)
            .ok_or_else(|| self.err(start))?;
        let slice = &self.bytes[start..start + rel];
        self.pos = start + rel + 1;
        Ok(slice)
    }

    fn read_usize(&mut self, delim: u8) -> AppResult<usize> {
        let raw = self.read_until(delim)?;
        let s = std::str::from_utf8(raw).map_err(|_| self.err(self.pos))?;
        s.parse::<usize>().map_err(|_| self.err(self.pos))
    }

    fn read_str_payload(&mut self, len: usize) -> AppResult<String> {
        self.expect_byte(b'"')?;
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| self.err(self.pos))?;
        if end > self.bytes.len() {
            return Err(self.err(self.pos));
        }
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        self.expect_byte(b'"')?;
        Ok(String::from_utf8_lossy(slice).into_owned())
    }

    fn read_value(&mut self, depth: usize) -> AppResult<Value> {
        if depth > MAX_PHP_DEPTH {
            return Err(AppError::new(
                ErrorCode::Internal,
                "PHP 序列化嵌套层级超过安全上限 (64)",
            ));
        }
        let tag = self.peek().ok_or_else(|| self.err(self.pos))?;
        self.pos += 1;

        match tag {
            b'N' => {
                self.expect_byte(b';')?;
                Ok(Value::Null)
            }
            b'b' => {
                self.expect_byte(b':')?;
                let raw = self.read_until(b';')?;
                match raw {
                    b"1" => Ok(Value::Bool(true)),
                    b"0" => Ok(Value::Bool(false)),
                    _ => Err(self.err(self.pos)),
                }
            }
            b'i' => {
                self.expect_byte(b':')?;
                let raw = self.read_until(b';')?;
                let s = std::str::from_utf8(raw).map_err(|_| self.err(self.pos))?;
                if let Ok(n) = s.parse::<i64>() {
                    Ok(Value::Number(Number::from(n)))
                } else {
                    Ok(Value::String(s.to_string()))
                }
            }
            b'd' => {
                self.expect_byte(b':')?;
                let raw = self.read_until(b';')?;
                let s = std::str::from_utf8(raw).map_err(|_| self.err(self.pos))?;
                if let Ok(f) = s.parse::<f64>() {
                    if let Some(num) = Number::from_f64(f) {
                        return Ok(Value::Number(num));
                    }
                }
                Ok(Value::String(s.to_string()))
            }
            b's' => {
                self.expect_byte(b':')?;
                let len = self.read_usize(b':')?;
                let text = self.read_str_payload(len)?;
                self.expect_byte(b';')?;
                Ok(Value::String(text))
            }
            b'a' => {
                self.expect_byte(b':')?;
                let count = self.read_usize(b':')?;
                self.expect_byte(b'{')?;
                let mut pairs: Vec<(Value, Value)> = Vec::with_capacity(count.min(4096));
                for _ in 0..count {
                    let k = self.read_value(depth + 1)?;
                    let v = self.read_value(depth + 1)?;
                    pairs.push((k, v));
                }
                self.expect_byte(b'}')?;

                let is_seq = pairs.iter().enumerate().all(|(idx, (k, _))| match k {
                    Value::Number(n) => n.as_u64() == Some(idx as u64),
                    _ => false,
                });
                if is_seq {
                    Ok(Value::Array(pairs.into_iter().map(|(_, v)| v).collect()))
                } else {
                    let mut map = Map::with_capacity(pairs.len());
                    for (k, v) in pairs {
                        let key_str = match k {
                            Value::String(s) => s,
                            Value::Number(n) => n.to_string(),
                            Value::Bool(b) => (if b { "1" } else { "0" }).to_string(),
                            Value::Null => String::new(),
                            other => other.to_string(),
                        };
                        map.insert(key_str, v);
                    }
                    Ok(Value::Object(map))
                }
            }
            b'O' => {
                self.expect_byte(b':')?;
                let class_len = self.read_usize(b':')?;
                let class_name = self.read_str_payload(class_len)?;
                self.expect_byte(b':')?;
                let count = self.read_usize(b':')?;
                self.expect_byte(b'{')?;
                let mut map = Map::with_capacity(count.min(4096) + 1);
                map.insert("__class".to_string(), Value::String(class_name));
                for _ in 0..count {
                    let k = self.read_value(depth + 1)?;
                    let v = self.read_value(depth + 1)?;
                    let raw_key = match k {
                        Value::String(s) => {
                            // Strip PHP protected/private `\0*\0` or `\0Class\0` prefix
                            s.rsplit('\0').next().unwrap_or(&s).to_string()
                        }
                        Value::Number(n) => n.to_string(),
                        other => other.to_string(),
                    };
                    map.insert(raw_key, v);
                }
                self.expect_byte(b'}')?;
                Ok(Value::Object(map))
            }
            b'C' => {
                self.expect_byte(b':')?;
                let class_len = self.read_usize(b':')?;
                let class_name = self.read_str_payload(class_len)?;
                self.expect_byte(b':')?;
                let data_len = self.read_usize(b':')?;
                self.expect_byte(b'{')?;
                let end = self
                    .pos
                    .checked_add(data_len)
                    .ok_or_else(|| self.err(self.pos))?;
                if end > self.bytes.len() {
                    return Err(self.err(self.pos));
                }
                let raw_data = String::from_utf8_lossy(&self.bytes[self.pos..end]).into_owned();
                self.pos = end;
                self.expect_byte(b'}')?;
                let mut map = Map::new();
                map.insert("__class".to_string(), Value::String(class_name));
                map.insert("__data".to_string(), Value::String(raw_data));
                Ok(Value::Object(map))
            }
            _ => Err(self.err(self.pos.saturating_sub(1))),
        }
    }
}

fn serialize_php_value(val: &Value, out: &mut String) {
    match val {
        Value::Null => out.push_str("N;"),
        Value::Bool(b) => out.push_str(if *b { "b:1;" } else { "b:0;" }),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                out.push_str(&format!("i:{i};"));
            } else if let Some(u) = n.as_u64() {
                out.push_str(&format!("i:{u};"));
            } else if let Some(f) = n.as_f64() {
                out.push_str(&format!("d:{f};"));
            }
        }
        Value::String(s) => {
            // Rust `str::len()` is exact UTF-8 byte length — 100% PHP compatible!
            out.push_str(&format!("s:{}:\"{s}\";", s.len()));
        }
        Value::Array(arr) => {
            out.push_str(&format!("a:{}:{{", arr.len()));
            for (idx, item) in arr.iter().enumerate() {
                out.push_str(&format!("i:{idx};"));
                serialize_php_value(item, out);
            }
            out.push('}');
        }
        Value::Object(map) => {
            out.push_str(&format!("a:{}:{{", map.len()));
            for (k, v) in map {
                out.push_str(&format!("s:{}:\"{k}\";", k.len()));
                serialize_php_value(v, out);
            }
            out.push('}');
        }
    }
}

pub fn handle(action: &str, payload: &str, options: &Value) -> AppResult<CodecTransformResponse> {
    match action {
        "unserialize" => {
            let mut parser = PhpParser::new(payload);
            let value = parser.read_value(0)?;
            if parser.pos < parser.bytes.len() {
                return Err(parser.err(parser.pos));
            }
            let indent = match options.get("indent").and_then(|v| {
                v.as_str()
                    .and_then(|s| s.parse::<usize>().ok())
                    .or_else(|| v.as_u64().map(|n| n as usize))
            }) {
                Some(4) => 4,
                _ => 2,
            };
            let indent_bytes = if indent == 4 { b"    ".as_slice() } else { b"  ".as_slice() };
            let formatter = serde_json::ser::PrettyFormatter::with_indent(indent_bytes);
            let mut buf = Vec::new();
            let mut ser = serde_json::Serializer::with_formatter(&mut buf, formatter);
            serde::Serialize::serialize(&value, &mut ser)
                .map_err(|_| AppError::new(ErrorCode::Internal, "JSON 输出失败"))?;
            let output = String::from_utf8(buf)
                .map_err(|_| AppError::new(ErrorCode::Internal, "UTF-8 编码异常"))?;
            Ok(CodecTransformResponse::new(output, Some("json"), true))
        }
        "serialize" => {
            let val: Value = serde_json::from_str(payload).map_err(|err| {
                AppError::new(
                    ErrorCode::Internal,
                    format!("Invalid JSON at line {}, col {}", err.line(), err.column()),
                )
            })?;
            let mut out = String::new();
            serialize_php_value(&val, &mut out);
            Ok(CodecTransformResponse::new(out, Some("text"), false))
        }
        _ => Err(AppError::new(
            ErrorCode::Internal,
            format!("Unsupported php-serialize action: {action}"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_byte_length_chinese_and_emoji_roundtrip() {
        let json = r#"{"msg":"秘银SQL🚀✨","nums":[1,2,3],"flag":true,"empty":null}"#;
        let ser = handle("serialize", json, &Value::Null).unwrap();
        // "秘银SQL🚀✨" = 3 + 3 + 1 + 1 + 1 + 4 + 3 = 16 UTF-8 bytes
        assert!(ser.output.contains(r#"s:16:"秘银SQL🚀✨";"#));

        let back = handle("unserialize", &ser.output, &Value::Null).unwrap();
        let parsed: Value = serde_json::from_str(&back.output).unwrap();
        assert_eq!(parsed["msg"], "秘银SQL🚀✨");
        assert_eq!(parsed["nums"], serde_json::json!([1, 2, 3]));
        assert_eq!(parsed["flag"], true);
        assert!(parsed["empty"].is_null());
    }

    #[test]
    fn unserializes_php_object_and_sanitizes_errors() {
        let obj = r#"O:4:"User":2:{s:2:"id";i:42;s:4:"name";s:6:"秘银";}"#;
        let res = handle("unserialize", obj, &Value::Null).unwrap();
        let parsed: Value = serde_json::from_str(&res.output).unwrap();
        assert_eq!(parsed["__class"], "User");
        assert_eq!(parsed["id"], 42);
        assert_eq!(parsed["name"], "秘银");

        let err = handle("unserialize", r#"s:999:"SECRET_LEAK""#, &Value::Null).unwrap_err();
        assert!(err.message.contains("byte offset"));
        assert!(!err.message.contains("SECRET_LEAK"));
    }
}

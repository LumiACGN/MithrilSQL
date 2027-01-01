use std::io::{Read, Write};

use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use flate2::read::{GzDecoder, ZlibDecoder};
use flate2::write::{GzEncoder, ZlibEncoder};
use flate2::Compression;
use serde_json::Value;

use crate::codecs::{CodecMetaEntry, CodecTransformResponse};
use crate::error::{AppError, AppResult, ErrorCode};

/// Hard ceiling for decompressed output to defend against gzip/zlib bombs.
pub const MAX_DECOMPRESS_BYTES: u64 = 10 * 1024 * 1024;
const MAX_INPUT_BYTES: usize = 16 * 1024 * 1024;

fn format_bytes(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.2} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn is_gzip_magic(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0] == 0x1F && bytes[1] == 0x8B
}

fn is_zlib_magic(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0] == 0x78 && matches!(bytes[1], 0x01 | 0x5E | 0x9C | 0xDA)
}

fn decode_encoded_bytes(input: &str) -> AppResult<(Vec<u8>, &'static str)> {
    if input.len() > MAX_INPUT_BYTES {
        return Err(AppError::new(
            ErrorCode::Internal,
            "压缩输入超过 16 MB 安全上限，已中止处理",
        ));
    }

    let compact: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_empty() {
        return Err(AppError::new(ErrorCode::Internal, "输入为空"));
    }

    let hex_candidate = compact
        .strip_prefix("0x")
        .or_else(|| compact.strip_prefix("0X"))
        .unwrap_or(&compact);

    if hex_candidate.len() >= 4
        && hex_candidate.len() % 2 == 0
        && hex_candidate.bytes().all(|b| b.is_ascii_hexdigit())
    {
        if let Ok(decoded) = hex::decode(hex_candidate) {
            if is_gzip_magic(&decoded) || is_zlib_magic(&decoded) {
                return Ok((decoded, "Hex"));
            }
        }
    }

    let bytes = STANDARD
        .decode(&compact)
        .or_else(|_| STANDARD_NO_PAD.decode(&compact))
        .or_else(|_| URL_SAFE.decode(&compact))
        .or_else(|_| URL_SAFE_NO_PAD.decode(&compact))
        .map_err(|_| {
            AppError::new(
                ErrorCode::Internal,
                "无法识别为有效的 Base64 或 Hex 压缩数据",
            )
        })?;

    Ok((bytes, "Base64"))
}

/// Reads from a decompression stream up to `MAX_DECOMPRESS_BYTES` strictly.
/// Reading even 1 byte past the ceiling aborts immediately to defeat zip bombs.
fn read_bounded<R: Read>(reader: R) -> AppResult<Vec<u8>> {
    let mut bounded = reader.take(MAX_DECOMPRESS_BYTES + 1);
    let mut out = Vec::new();
    let mut chunk = [0u8; 8192];

    loop {
        let n = bounded.read(&mut chunk).map_err(|_| {
            AppError::new(
                ErrorCode::Internal,
                "解压失败：数据流损坏或格式不匹配",
            )
        })?;
        if n == 0 {
            break;
        }
        if (out.len() as u64).saturating_add(n as u64) > MAX_DECOMPRESS_BYTES {
            return Err(AppError::new(
                ErrorCode::Internal,
                "解压结果超过 10 MB 安全上限，已中止以防止内存溢出",
            ));
        }
        out.extend_from_slice(&chunk[..n]);
    }
    Ok(out)
}

fn finish_decompress(
    decompressed: Vec<u8>,
    compressed_len: usize,
    input_encoding: &str,
    algo_label: &str,
) -> CodecTransformResponse {
    let decompressed_len = decompressed.len();
    let ratio = if compressed_len > 0 {
        format!("{:.2}x", decompressed_len as f64 / compressed_len as f64)
    } else {
        "—".to_string()
    };

    let (output, utf8_note) = match String::from_utf8(decompressed) {
        Ok(s) => (s, None),
        Err(err) => {
            let lossy = String::from_utf8_lossy(&err.into_bytes()).into_owned();
            (lossy, Some("非严格 UTF-8（已使用替换字符显示）"))
        }
    };

    let mut meta = vec![
        CodecMetaEntry {
            label: "算法".to_string(),
            value: algo_label.to_string(),
        },
        CodecMetaEntry {
            label: "输入编码".to_string(),
            value: input_encoding.to_string(),
        },
        CodecMetaEntry {
            label: "压缩体积".to_string(),
            value: format_bytes(compressed_len),
        },
        CodecMetaEntry {
            label: "解压体积".to_string(),
            value: format_bytes(decompressed_len),
        },
        CodecMetaEntry {
            label: "膨胀比".to_string(),
            value: ratio,
        },
    ];
    if let Some(note) = utf8_note {
        meta.push(CodecMetaEntry {
            label: "编码提示".to_string(),
            value: note.to_string(),
        });
    }

    CodecTransformResponse::new(output, Some("text"), true).with_meta(meta)
}

pub fn handle(action: &str, payload: &str, options: &Value) -> AppResult<CodecTransformResponse> {
    match action {
        "gzipDecompress" => {
            let (bytes, enc) = decode_encoded_bytes(payload)?;
            if !is_gzip_magic(&bytes) {
                return Err(AppError::new(
                    ErrorCode::Internal,
                    "数据头不匹配 Gzip 魔数 (1F 8B)",
                ));
            }
            let dec = read_bounded(GzDecoder::new(&bytes[..]))?;
            Ok(finish_decompress(dec, bytes.len(), enc, "Gzip (1F 8B)"))
        }
        "zlibDecompress" => {
            let (bytes, enc) = decode_encoded_bytes(payload)?;
            if !is_zlib_magic(&bytes) {
                return Err(AppError::new(
                    ErrorCode::Internal,
                    "数据头不匹配 Zlib 魔数 (78 01/5E/9C/DA)",
                ));
            }
            let dec = read_bounded(ZlibDecoder::new(&bytes[..]))?;
            Ok(finish_decompress(dec, bytes.len(), enc, "Zlib"))
        }
        "gzipCompress" | "zlibCompress" => {
            if payload.len() > MAX_INPUT_BYTES {
                return Err(AppError::new(
                    ErrorCode::Internal,
                    "输入超过 16 MB 安全上限，已中止压缩",
                ));
            }
            let out_enc = options
                .get("outputEncoding")
                .and_then(Value::as_str)
                .unwrap_or("base64");

            let (compressed, algo_label) = if action == "gzipCompress" {
                let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
                encoder.write_all(payload.as_bytes()).map_err(|_| {
                    AppError::new(ErrorCode::Internal, "Gzip 压缩失败")
                })?;
                let out = encoder.finish().map_err(|_| {
                    AppError::new(ErrorCode::Internal, "Gzip 压缩结束失败")
                })?;
                (out, "Gzip")
            } else {
                let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
                encoder.write_all(payload.as_bytes()).map_err(|_| {
                    AppError::new(ErrorCode::Internal, "Zlib 压缩失败")
                })?;
                let out = encoder.finish().map_err(|_| {
                    AppError::new(ErrorCode::Internal, "Zlib 压缩结束失败")
                })?;
                (out, "Zlib")
            };

            let encoded = if out_enc.eq_ignore_ascii_case("hex") {
                hex::encode(&compressed)
            } else {
                STANDARD.encode(&compressed)
            };

            let meta = vec![
                CodecMetaEntry {
                    label: "算法".to_string(),
                    value: algo_label.to_string(),
                },
                CodecMetaEntry {
                    label: "原始体积".to_string(),
                    value: format_bytes(payload.len()),
                },
                CodecMetaEntry {
                    label: "压缩体积".to_string(),
                    value: format_bytes(compressed.len()),
                },
                CodecMetaEntry {
                    label: "输出编码".to_string(),
                    value: if out_enc.eq_ignore_ascii_case("hex") {
                        "Hex".to_string()
                    } else {
                        "Base64".to_string()
                    },
                },
            ];

            Ok(CodecTransformResponse::new(encoded, Some("text"), false).with_meta(meta))
        }
        _ => Err(AppError::new(
            ErrorCode::Internal,
            format!("Unsupported compress action: {action}"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gzip_and_zlib_roundtrip_base64_and_hex() {
        let sample = r#"{"name":"秘银SQL","ok":true}"#;
        for enc in ["base64", "hex"] {
            let opts = serde_json::json!({ "outputEncoding": enc });
            let gz = handle("gzipCompress", sample, &opts).unwrap();
            let gz_back = handle("gzipDecompress", &gz.output, &Value::Null).unwrap();
            assert_eq!(gz_back.output, sample);
            assert!(gz_back.can_chain);

            let zl = handle("zlibCompress", sample, &opts).unwrap();
            let zl_back = handle("zlibDecompress", &zl.output, &Value::Null).unwrap();
            assert_eq!(zl_back.output, sample);
            assert!(zl_back.can_chain);
        }
    }

    #[test]
    fn blocks_gzip_and_zlib_decompression_bombs_at_10mb() {
        let bomb_zeros = vec![0u8; 12 * 1024 * 1024];

        let mut gz_enc = GzEncoder::new(Vec::new(), Compression::fast());
        gz_enc.write_all(&bomb_zeros).unwrap();
        let gz_b64 = STANDARD.encode(gz_enc.finish().unwrap());
        let gz_err = handle("gzipDecompress", &gz_b64, &Value::Null).unwrap_err();
        assert!(gz_err.message.contains("10 MB"));

        let mut zl_enc = ZlibEncoder::new(Vec::new(), Compression::fast());
        zl_enc.write_all(&bomb_zeros).unwrap();
        let zl_b64 = STANDARD.encode(zl_enc.finish().unwrap());
        let zl_err = handle("zlibDecompress", &zl_b64, &Value::Null).unwrap_err();
        assert!(zl_err.message.contains("10 MB"));
    }
}

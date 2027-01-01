use serde_json::Value;
use sha1::Digest;

use crate::codecs::{CodecMetaEntry, CodecTransformResponse};
use crate::error::{AppError, AppResult, ErrorCode};

fn maybe_upper(s: String, upper: bool) -> String {
    if upper {
        s.to_ascii_uppercase()
    } else {
        s
    }
}

pub fn handle(action: &str, payload: &str, options: &Value) -> AppResult<CodecTransformResponse> {
    let upper = options
        .get("uppercase")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let bytes = payload.as_bytes();

    let md5_hex = maybe_upper(format!("{:x}", md5::compute(bytes)), upper);
    let sha1_hex = maybe_upper(hex::encode(sha1::Sha1::digest(bytes)), upper);
    let sha256_hex = maybe_upper(hex::encode(sha2::Sha256::digest(bytes)), upper);

    let meta = vec![
        CodecMetaEntry {
            label: "UTF-8 字节数".to_string(),
            value: format!("{} B", bytes.len()),
        },
        CodecMetaEntry {
            label: "MD5".to_string(),
            value: md5_hex.clone(),
        },
        CodecMetaEntry {
            label: "SHA-1".to_string(),
            value: sha1_hex.clone(),
        },
        CodecMetaEntry {
            label: "SHA-256".to_string(),
            value: sha256_hex.clone(),
        },
    ];

    let output = match action {
        "all" => format!("MD5:    {md5_hex}\nSHA-1:  {sha1_hex}\nSHA-256:{sha256_hex}"),
        "md5" => md5_hex,
        "sha1" => sha1_hex,
        "sha256" => sha256_hex,
        _ => {
            return Err(AppError::new(
                ErrorCode::Internal,
                format!("Unsupported hash action: {action}"),
            ))
        }
    };

    Ok(CodecTransformResponse::new(output, Some("text"), false).with_meta(meta))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_standard_hash_vectors() {
        let empty = handle("all", "", &Value::Null).unwrap();
        assert!(empty.output.contains("d41d8cd98f00b204e9800998ecf8427e"));
        assert!(empty.output.contains("da39a3ee5e6b4b0d3255bfef95601890afd80709"));
        assert!(empty.output.contains("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"));

        let hello_up = handle(
            "md5",
            "hello",
            &serde_json::json!({ "uppercase": true }),
        )
        .unwrap();
        assert_eq!(hello_up.output, "5D41402ABC4B2A76B9719D911017C592");

        let zh = handle("sha256", "秘银SQL", &Value::Null).unwrap();
        assert_eq!(zh.output.len(), 64);
    }
}

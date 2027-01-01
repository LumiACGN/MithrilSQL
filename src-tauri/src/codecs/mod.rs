use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{AppError, AppResult, ErrorCode};

pub mod compress;
pub mod hash;
pub mod json_large;
pub mod php_large;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodecMetaEntry {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodecTransformResponse {
    pub output: String,
    pub language: Option<String>,
    pub meta: Vec<CodecMetaEntry>,
    pub can_chain: bool,
}

impl CodecTransformResponse {
    pub fn new(output: String, language: Option<&str>, can_chain: bool) -> Self {
        Self {
            output,
            language: language.map(ToOwned::to_owned),
            meta: Vec::new(),
            can_chain,
        }
    }

    pub fn with_meta(mut self, meta: Vec<CodecMetaEntry>) -> Self {
        self.meta = meta;
        self
    }
}

pub fn dispatch_transform(
    codec_id: &str,
    action: &str,
    payload: &str,
    options: &Value,
) -> AppResult<CodecTransformResponse> {
    match codec_id {
        "compress" => compress::handle(action, payload, options),
        "hash" => hash::handle(action, payload, options),
        "json" => json_large::handle(action, payload, options),
        "php-serialize" => php_large::handle(action, payload, options),
        _ => Err(AppError::new(
            ErrorCode::Internal,
            format!("Unsupported backend codec: {codec_id}"),
        )),
    }
}

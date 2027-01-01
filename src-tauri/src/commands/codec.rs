use serde_json::Value;

use crate::codecs::{dispatch_transform, CodecTransformResponse};
use crate::error::{AppError, AppResult, ErrorCode};

#[tauri::command]
pub async fn codec_transform(
    codec_id: String,
    action: String,
    payload: String,
    options: Option<Value>,
) -> AppResult<CodecTransformResponse> {
    let opts = options.unwrap_or(Value::Null);
    tokio::task::spawn_blocking(move || dispatch_transform(&codec_id, &action, &payload, &opts))
        .await
        .map_err(|_| AppError::new(ErrorCode::Internal, "Codec worker thread interrupted"))?
}

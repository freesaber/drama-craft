use crate::storage::{self, AppError, Result};
use reqwest::{header, Client};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    path::Path,
    sync::{Mutex, OnceLock},
};
use uuid::Uuid;

pub const MAX_IMAGE_BYTES: usize = 30 * 1024 * 1024;
pub const MAX_AUDIO_BYTES: usize = 15 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderBalance {
    pub balance: String,
    pub platform: String,
}

#[derive(Debug, Clone)]
pub struct SubmittedRun {
    pub run_id: String,
    pub thread_id: String,
    pub status: &'static str,
    pub web_thread_link: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PolledRun {
    pub status: &'static str,
    pub remote_url: Option<String>,
    pub error: Option<String>,
}

pub type AssetCacheKey = (String, String, String);

fn upload_cache() -> &'static Mutex<HashMap<AssetCacheKey, String>> {
    static CACHE: OnceLock<Mutex<HashMap<AssetCacheKey, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn evict_cached_assets(keys: &[AssetCacheKey]) {
    if keys.is_empty() {
        return;
    }
    if let Ok(mut guard) = upload_cache().lock() {
        for key in keys {
            guard.remove(key);
        }
    }
}

pub fn format_bearer(token: &str) -> String {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let has_bearer = trimmed
        .get(..7)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("bearer "));
    if has_bearer {
        trimmed.to_owned()
    } else {
        format!("Bearer {trimmed}")
    }
}

pub fn media_mime(path: &Path, is_audio: bool, reference: &str) -> Result<&'static str> {
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if is_audio {
        match ext.as_str() {
            "wav" => Ok("audio/wav"),
            "mp3" => Ok("audio/mpeg"),
            _ => Err(AppError::new(
                "media",
                format!("小云雀参考音频仅支持 WAV 或 MP3 格式：{reference}"),
            )),
        }
    } else {
        match ext.as_str() {
            "jpg" | "jpeg" => Ok("image/jpeg"),
            "png" => Ok("image/png"),
            "webp" => Ok("image/webp"),
            "bmp" => Ok("image/bmp"),
            "tiff" | "tif" => Ok("image/tiff"),
            "gif" => Ok("image/gif"),
            "heic" => Ok("image/heic"),
            "heif" => Ok("image/heif"),
            _ => Err(AppError::new(
                "media",
                format!("小云雀参考图片不支持该格式：{reference}"),
            )),
        }
    }
}

pub fn build_multipart_file_body(
    boundary: &str,
    filename: &str,
    mime_type: &str,
    bytes: &[u8],
) -> Vec<u8> {
    let safe_name: String = filename
        .chars()
        .map(|ch| match ch {
            '"' | '\\' | '\r' | '\n' => '_',
            _ => ch,
        })
        .collect();
    let header = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{safe_name}\"\r\nContent-Type: {mime_type}\r\n\r\n"
    );
    let mut body = Vec::with_capacity(header.len() + bytes.len() + boundary.len() + 8);
    body.extend_from_slice(header.as_bytes());
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

pub fn is_seedance_20(model: &str) -> bool {
    matches!(
        model.trim().to_ascii_lowercase().as_str(),
        "seedance2.0_vision"
            | "seedance2.0_fast_vision"
            | "seedance_2.0_mini"
            | "seedance_2.0_mini_lite"
    )
}

pub fn is_seedance_25(model: &str) -> bool {
    model.trim().eq_ignore_ascii_case("seedance_2.5")
}

pub fn validate_input(
    model: &str,
    prompt: &str,
    duration: i16,
    resolved_resolution: &str,
    image_refs: &[String],
    audio_refs: &[String],
    task_mode: Option<&str>,
) -> Result<(&'static str, &'static str, bool)> {
    let trimmed_model = model.trim();
    if trimmed_model.is_empty() {
        return Err(AppError::new(
            "config",
            "请先在视频 API 设置中填写小云雀模型名称",
        ));
    }
    if prompt.trim().is_empty() || prompt.chars().count() > 25_000 {
        return Err(AppError::new("input", "视频提示词须为 1—25000 个字符"));
    }
    if !(1..=120).contains(&duration) {
        return Err(AppError::new(
            "input",
            "小云雀视频时长须为 1—120 秒之间的整数",
        ));
    }
    let (resolution, ratio) = crate::settings::parse_xiaoyunque_resolution(resolved_resolution)?;
    let seedance20_no_1080p = matches!(
        trimmed_model.to_ascii_lowercase().as_str(),
        "seedance2.0_fast_vision" | "seedance_2.0_mini" | "seedance_2.0_mini_lite"
    );
    if resolution == "1080p" && seedance20_no_1080p {
        return Err(AppError::new(
            "input",
            format!("小云雀 {trimmed_model} 不支持 1080p 分辨率，请改用 480p 或 720p"),
        ));
    }
    let use_first_frame = task_mode.is_some_and(|mode| mode.eq_ignore_ascii_case("first_frame"));
    if use_first_frame {
        if !(1..=2).contains(&image_refs.len()) || !audio_refs.is_empty() {
            return Err(AppError::new(
                "input",
                "小云雀首尾帧模式（generate_type=1）支持 1—2 张图片，且不可混传音频",
            ));
        }
        return Ok((resolution, ratio, true));
    }
    if is_seedance_20(trimmed_model) {
        if image_refs.len() > 9 || audio_refs.len() > 3 {
            return Err(AppError::new(
                "input",
                "Seedance 2.0 最多支持 9 张参考图片与 3 段参考音频",
            ));
        }
        if !audio_refs.is_empty() && image_refs.is_empty() {
            return Err(AppError::new(
                "input",
                "Seedance 2.0 音频参考不能单独提交，请同时上传至少一张图片素材",
            ));
        }
    } else if is_seedance_25(trimmed_model) && (image_refs.len() > 30 || audio_refs.len() > 10) {
        return Err(AppError::new(
            "input",
            "Seedance 2.5 最多支持 30 张参考图片与 10 段参考音频",
        ));
    }
    Ok((resolution, ratio, false))
}

fn ret_code_string(value: &Value) -> String {
    match value.get("ret") {
        Some(Value::String(s)) => s.trim().to_owned(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn is_auth_or_expired_error(status: Option<reqwest::StatusCode>, ret: &str, errmsg: &str) -> bool {
    if matches!(
        status,
        Some(reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN)
    ) {
        return true;
    }
    if matches!(ret.trim(), "401" | "403") {
        return true;
    }
    let lower = errmsg.to_ascii_lowercase();
    let auth_keywords = [
        "expired",
        "expire",
        "unauthorized",
        "unauthenticated",
        "invalid token",
        "token invalid",
        "invalid key",
        "invalid access",
        "access key",
        "access_key",
        "api key",
        "apikey",
        "auth fail",
        "authentication",
        "permission denied",
        "过期",
        "已失效",
        "密钥无效",
        "密钥错误",
        "无效密钥",
        "鉴权",
        "认证失败",
        "未授权",
        "未登录",
        "凭证",
    ];
    auth_keywords.iter().any(|kw| lower.contains(kw))
}

fn format_auth_expired_message(detail: &str, log_id: &str) -> String {
    let base = format!(
        "小云雀 Access Key 无效或已过期（{detail}）。小云雀密钥有有效期限制（7/30/90/365 天），请前往小云雀官网【CLI/API → API】重新生成密钥，并在「模型设置 → 平台账号」中更新（可点击「查积分」验证是否生效）。"
    );
    if log_id.trim().is_empty() {
        base
    } else {
        format!("{base}（log_id: {}）", log_id.trim())
    }
}

pub fn format_error_message(ret: &str, errmsg: &str, log_id: &str) -> String {
    let detail = if errmsg.trim().is_empty() {
        format!("错误码 {ret}")
    } else {
        errmsg.trim().to_owned()
    };
    if is_auth_or_expired_error(None, ret, errmsg) {
        return format_auth_expired_message(&detail, log_id);
    }
    let prefix = match ret {
        "2" => format!(
            "小云雀参数或密钥错误：{detail}（如密钥已过期或无效，请在「模型设置 → 平台账号」点击「查积分」验证并更新 Access Key）"
        ),
        "10" | "15" | "16010" => format!("小云雀限流：{detail}，请稍后重试"),
        "12001" | "12004" | "12005" | "12006" | "12015" => {
            format!("小云雀内容安全审核未通过：{detail}")
        }
        "5" => format!("小云雀服务暂时异常：{detail}"),
        _ => format!("小云雀接口错误（ret={ret}）：{detail}"),
    };
    if log_id.trim().is_empty() {
        prefix
    } else {
        format!("{prefix}（log_id: {}）", log_id.trim())
    }
}

pub async fn envelope(response: reqwest::Response) -> Result<Value> {
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|e| AppError::new("network", e.to_string()))?;
    let parsed = serde_json::from_str::<Value>(&text).ok();
    if !status.is_success() {
        if let Some(value) = parsed {
            let ret = ret_code_string(&value);
            let errmsg = value.get("errmsg").and_then(Value::as_str).unwrap_or(&text);
            let log_id = value
                .get("log_id")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if is_auth_or_expired_error(Some(status), &ret, errmsg) {
                let detail = if errmsg.trim().is_empty() {
                    status.to_string()
                } else {
                    errmsg.trim().to_owned()
                };
                return Err(AppError::new(
                    "auth",
                    format_auth_expired_message(&detail, log_id),
                ));
            }
            if !ret.is_empty() {
                return Err(AppError::new(
                    "api",
                    format_error_message(&ret, errmsg, log_id),
                ));
            }
        }
        if is_auth_or_expired_error(Some(status), "", &text) {
            let detail = if text.trim().is_empty() {
                status.to_string()
            } else {
                format!("{status}：{text}")
            };
            return Err(AppError::new(
                "auth",
                format_auth_expired_message(&detail, ""),
            ));
        }
        return Err(AppError::new(
            "api",
            format!("小云雀 API 返回 {status}：{text}"),
        ));
    }
    let value = parsed
        .ok_or_else(|| AppError::new("api", format!("小云雀 API 返回内容不是 JSON：{text}")))?;
    let ret = ret_code_string(&value);
    if !ret.is_empty() && ret != "0" {
        let errmsg = value
            .get("errmsg")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let log_id = value
            .get("log_id")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let code = if is_auth_or_expired_error(None, &ret, errmsg) {
            "auth"
        } else {
            "api"
        };
        return Err(AppError::new(
            code,
            format_error_message(&ret, errmsg, log_id),
        ));
    }
    Ok(value)
}

pub fn parse_run_state(value: Option<&Value>) -> &'static str {
    let raw = match value {
        Some(Value::Number(n)) => n.as_i64().map(|v| v.to_string()).unwrap_or_default(),
        Some(Value::String(s)) => s.trim().to_owned(),
        _ => String::new(),
    };
    match raw.as_str() {
        "1" => "queued",
        "2" => "running",
        "3" => "completed",
        "4" => "failed",
        "5" => "cancelled",
        _ => "running",
    }
}

pub fn format_fail_reason(data: &Value, default_message: &str) -> String {
    let Some(reason) = data.get("fail_reason").filter(|v| !v.is_null()) else {
        return default_message.to_owned();
    };
    let code = match reason.get("code") {
        Some(Value::String(s)) => s.trim().to_owned(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    let message = reason
        .get("message")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    match (code.is_empty(), message.is_empty()) {
        (false, false) => format!("{code}：{message}"),
        (false, true) => code,
        (true, false) => message.to_owned(),
        (true, true) => default_message.to_owned(),
    }
}

pub async fn upload_media(
    client: &Client,
    upload_url: &str,
    provider_id: &str,
    root: &Path,
    document: &str,
    reference: &str,
    is_audio: bool,
) -> Result<(String, AssetCacheKey)> {
    if reference.starts_with("http://") || reference.starts_with("https://") {
        return Err(AppError::new(
            "media",
            format!("小云雀接口暂不支持直接传远程 URL，请使用项目内或本地文件：{reference}"),
        ));
    }
    let media = storage::resolve_media(root, document, reference)?;
    let path_str = media
        .path
        .ok_or_else(|| AppError::new("media", format!("参考素材不存在：{reference}")))?;
    let path = Path::new(&path_str);
    let mime_type = media_mime(path, is_audio, reference)?;
    let bytes = fs::read(path)?;
    if is_audio {
        if bytes.len() > MAX_AUDIO_BYTES {
            return Err(AppError::new(
                "media",
                format!("参考音频超过小云雀 15 MB 大小限制：{reference}"),
            ));
        }
    } else if bytes.len() >= MAX_IMAGE_BYTES {
        return Err(AppError::new(
            "media",
            format!("参考图片须小于 30 MB：{reference}"),
        ));
    }

    let digest = format!("{:x}", Sha256::digest(&bytes));
    let cache_key = (upload_url.to_owned(), provider_id.to_owned(), digest);
    if let Ok(guard) = upload_cache().lock() {
        if let Some(cached) = guard.get(&cache_key) {
            return Ok((cached.clone(), cache_key));
        }
    }

    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(if is_audio { "audio.wav" } else { "image.png" });
    let boundary = format!("----DramaCraftXyq{}", Uuid::new_v4().simple());
    let body = build_multipart_file_body(&boundary, filename, mime_type, &bytes);
    let value = envelope(
        client
            .post(upload_url)
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .header(header::ACCEPT, "application/json")
            .body(body)
            .send()
            .await
            .map_err(|e| AppError::new("network", e.to_string()))?,
    )
    .await?;

    let asset_id = value
        .get("data")
        .and_then(|d| d.get("pippit_asset_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::new("api", "小云雀上传成功，但返回缺少 data.pippit_asset_id"))?
        .to_owned();

    if let Ok(mut guard) = upload_cache().lock() {
        guard.insert(cache_key.clone(), asset_id.clone());
    }
    Ok((asset_id, cache_key))
}

#[allow(clippy::too_many_arguments)]
pub async fn submit_run(
    client: &Client,
    submit_url: &str,
    model: &str,
    prompt: &str,
    duration_sec: i16,
    resolution: &str,
    ratio: &str,
    use_first_frame: bool,
    image_ids: &[String],
    audio_ids: &[String],
) -> Result<SubmittedRun> {
    let mut tool_param = json!({
        "model": model.trim(),
        "prompt": prompt,
        "duration_sec": duration_sec,
        "ratio": ratio,
        "resolution": resolution,
    });
    if use_first_frame {
        tool_param["generate_type"] = json!(1);
    }
    if !image_ids.is_empty() {
        tool_param["images"] = Value::Array(
            image_ids
                .iter()
                .map(|id| json!({ "pippit_asset_id": id }))
                .collect(),
        );
    }
    if !audio_ids.is_empty() {
        tool_param["audios"] = Value::Array(
            audio_ids
                .iter()
                .map(|id| json!({ "pippit_asset_id": id }))
                .collect(),
        );
    }

    let mut all_assets: Vec<String> = Vec::with_capacity(image_ids.len() + audio_ids.len());
    all_assets.extend(image_ids.iter().cloned());
    all_assets.extend(audio_ids.iter().cloned());

    let mut body = json!({
        "message": prompt,
        "agent_name": "pippit_video_part_agent",
        "video_part_tool_param": tool_param,
    });
    if !all_assets.is_empty() {
        body["asset_ids"] = json!(all_assets);
    }

    let value = envelope(
        client
            .post(submit_url)
            .header(header::ACCEPT, "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::new("network", e.to_string()))?,
    )
    .await?;

    let data = value
        .get("data")
        .ok_or_else(|| AppError::new("api", "小云雀提交返回缺少 data"))?;
    let run = data
        .get("run")
        .ok_or_else(|| AppError::new("api", "小云雀提交返回缺少 data.run"))?;
    let run_id = run
        .get("run_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::new("api", "小云雀提交成功，但缺少 data.run.run_id"))?
        .to_owned();
    let thread_id = run
        .get("thread_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::new("api", "小云雀提交成功，但缺少 data.run.thread_id"))?
        .to_owned();
    let status = parse_run_state(run.get("state"));
    let web_thread_link = data
        .get("web_thread_link")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    Ok(SubmittedRun {
        run_id,
        thread_id,
        status,
        web_thread_link,
    })
}

pub async fn query_result(
    client: &Client,
    query_url: &str,
    thread_id: &str,
    run_id: &str,
) -> Result<PolledRun> {
    let value = envelope(
        client
            .post(query_url)
            .header(header::ACCEPT, "application/json")
            .json(&json!({
                "thread_id": thread_id,
                "run_id": run_id,
            }))
            .send()
            .await
            .map_err(|e| AppError::new("network", e.to_string()))?,
    )
    .await?;

    let data = value
        .get("data")
        .ok_or_else(|| AppError::new("api", "小云雀查询返回缺少 data"))?;
    let status = parse_run_state(data.get("run_state"));
    let remote_url = data
        .get("video_urls")
        .and_then(Value::as_array)
        .and_then(|urls| {
            urls.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .find(|url| url.starts_with("http://") || url.starts_with("https://"))
        })
        .map(ToOwned::to_owned);
    let error = match status {
        "failed" => Some(format_fail_reason(data, "视频生成失败")),
        "cancelled" => Some(format_fail_reason(data, "任务已取消")),
        _ => None,
    };
    Ok(PolledRun {
        status,
        remote_url,
        error,
    })
}

pub async fn query_credit_balance(base_url: &str, authorization: &str) -> Result<ProviderBalance> {
    let trimmed_base = base_url.trim().trim_end_matches('/');
    let url = reqwest::Url::parse(trimmed_base)
        .map_err(|_| AppError::new("config", "平台基础地址无效"))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(AppError::new("config", "平台基础地址须为 HTTP(S) URL"));
    }
    let bearer = format_bearer(authorization);
    if bearer.is_empty() {
        return Err(AppError::new("config", "请先填写并保存该平台账号的密钥"));
    }
    let mut headers = header::HeaderMap::new();
    headers.insert(
        header::AUTHORIZATION,
        header::HeaderValue::from_str(&bearer)
            .map_err(|_| AppError::new("config", "Authorization 内容无效"))?,
    );
    let client = Client::builder()
        .default_headers(headers)
        .no_proxy()
        .build()
        .map_err(|e| AppError::new("network", e.to_string()))?;

    let endpoint = format!("{trimmed_base}/api/biz/v1/skill/get_credit_balance");
    let value = envelope(
        client
            .post(endpoint)
            .header(header::ACCEPT, "application/json")
            .json(&json!({}))
            .send()
            .await
            .map_err(|e| AppError::new("network", e.to_string()))?,
    )
    .await?;

    let balance = match value.get("data").and_then(|d| d.get("total_remain_amount")) {
        Some(Value::String(s)) => s.trim().to_owned(),
        Some(Value::Number(n)) => n.to_string(),
        _ => {
            return Err(AppError::new(
                "api",
                "小云雀积分查询返回缺少 data.total_remain_amount",
            ));
        }
    };
    Ok(ProviderBalance {
        balance,
        platform: "xiaoyunque".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };

    fn read_http_request(stream: &mut std::net::TcpStream) -> String {
        let mut buffer = Vec::new();
        let mut chunk = [0_u8; 4096];
        let mut content_length = 0_usize;
        let mut header_end = None;
        loop {
            let count = stream.read(&mut chunk).unwrap();
            if count == 0 {
                break;
            }
            buffer.extend_from_slice(&chunk[..count]);
            if header_end.is_none() {
                if let Some(pos) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
                    header_end = Some(pos + 4);
                    let headers = String::from_utf8_lossy(&buffer[..pos]);
                    for line in headers.lines() {
                        if let Some((name, val)) = line.split_once(':') {
                            if name.eq_ignore_ascii_case("content-length") {
                                content_length = val.trim().parse().unwrap_or(0);
                            }
                        }
                    }
                }
            }
            if let Some(end) = header_end {
                if buffer.len() >= end + content_length {
                    break;
                }
            }
        }
        String::from_utf8_lossy(&buffer).into_owned()
    }

    fn write_json_response(stream: &mut std::net::TcpStream, body: &[u8]) {
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .unwrap();
        stream.write_all(body).unwrap();
    }

    #[test]
    fn validates_xiaoyunque_model_specific_rules() {
        let imgs = |n: usize| (0..n).map(|i| format!("img{i}.png")).collect::<Vec<_>>();
        let auds = |n: usize| (0..n).map(|i| format!("aud{i}.wav")).collect::<Vec<_>>();

        // 1080p blocked only for known Seedance 2.0 non-vision variants; newer models pass through.
        assert!(validate_input(
            "seedance2.0_vision",
            "提示词",
            10,
            "1080p横(16:9)",
            &imgs(1),
            &[],
            None
        )
        .is_ok());
        assert!(validate_input(
            "Seedance_2.6",
            "提示词",
            30,
            "1080p横(16:9)",
            &imgs(1),
            &[],
            None
        )
        .is_ok());
        assert!(validate_input(
            "Seedance_2.0_mini",
            "提示词",
            10,
            "1080p横(16:9)",
            &imgs(1),
            &[],
            None
        )
        .is_err());

        // Seedance 2.0 limits: 9 images, 3 audios, cannot submit audio alone
        assert!(validate_input(
            "Seedance_2.0_mini",
            "提示词",
            10,
            "720p横(16:9)",
            &imgs(9),
            &auds(3),
            None
        )
        .is_ok());
        assert!(validate_input(
            "Seedance_2.0_mini",
            "提示词",
            10,
            "720p横(16:9)",
            &imgs(10),
            &[],
            None
        )
        .is_err());
        assert!(validate_input(
            "Seedance_2.0_mini",
            "提示词",
            10,
            "720p横(16:9)",
            &[],
            &auds(1),
            None
        )
        .is_err());

        // Seedance 2.5 limits: 30 images, 10 audios
        assert!(validate_input(
            "Seedance_2.5",
            "提示词",
            10,
            "720p横(16:9)",
            &imgs(30),
            &auds(10),
            None
        )
        .is_ok());
        assert!(validate_input(
            "Seedance_2.5",
            "提示词",
            10,
            "720p横(16:9)",
            &imgs(31),
            &[],
            None
        )
        .is_err());

        // First/last frame mode: 1..=2 images, 0 audios
        assert_eq!(
            validate_input(
                "MiniMax-H3",
                "提示词",
                5,
                "720p竖(9:16)",
                &imgs(2),
                &[],
                Some("first_frame")
            )
            .unwrap(),
            ("720p", "9:16", true)
        );
        assert!(validate_input(
            "MiniMax-H3",
            "提示词",
            5,
            "720p竖(9:16)",
            &imgs(2),
            &auds(1),
            Some("first_frame")
        )
        .is_err());
    }

    #[test]
    fn parses_numeric_and_string_run_states_and_multipart_body() {
        assert_eq!(parse_run_state(Some(&json!(1))), "queued");
        assert_eq!(parse_run_state(Some(&json!("2"))), "running");
        assert_eq!(parse_run_state(Some(&json!(3))), "completed");
        assert_eq!(parse_run_state(Some(&json!("4"))), "failed");
        assert_eq!(parse_run_state(Some(&json!(5))), "cancelled");

        let body = build_multipart_file_body("b123", "test.png", "image/png", b"PNG");
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains("--b123\r\n"));
        assert!(text.contains("name=\"file\"; filename=\"test.png\""));
        assert!(text.contains("Content-Type: image/png"));
        assert!(text.ends_with("\r\n--b123--\r\n"));
    }

    #[test]
    fn queries_xiaoyunque_credit_balance_and_handles_ret_errors() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut ok_conn, _) = listener.accept().unwrap();
            let req1 = read_http_request(&mut ok_conn);
            assert!(req1.starts_with("POST /api/biz/v1/skill/get_credit_balance "));
            assert!(req1
                .to_ascii_lowercase()
                .contains("authorization: bearer xyq-ak"));
            write_json_response(
                &mut ok_conn,
                br#"{"ret":"0","errmsg":"","svr_time":"1788753600","log_id":"L1","data":{"total_remain_amount":"123"}}"#,
            );

            let (mut err_conn, _) = listener.accept().unwrap();
            let _ = read_http_request(&mut err_conn);
            write_json_response(
                &mut err_conn,
                r#"{"ret":"2","errmsg":"Ak已过期,请更换","log_id":"L2"}"#.as_bytes(),
            );

            let (mut unauth_conn, _) = listener.accept().unwrap();
            let _ = read_http_request(&mut unauth_conn);
            let body = b"Unauthorized";
            write!(
                unauth_conn,
                "HTTP/1.1 401 Unauthorized\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            unauth_conn.write_all(body).unwrap();
        });

        let base = format!("http://{addr}");
        let balance =
            tauri::async_runtime::block_on(query_credit_balance(&base, "xyq-ak")).unwrap();
        assert_eq!(balance.balance, "123");
        assert_eq!(balance.platform, "xiaoyunque");

        let err = tauri::async_runtime::block_on(query_credit_balance(&base, "Bearer xyq-ak"))
            .unwrap_err();
        assert_eq!(err.code, "auth");
        assert!(err.message.contains("Ak已过期"));
        assert!(err.message.contains("已过期"));
        assert!(err.message.contains("L2"));

        let unauth =
            tauri::async_runtime::block_on(query_credit_balance(&base, "expired-ak")).unwrap_err();
        assert_eq!(unauth.code, "auth");
        assert!(unauth.message.contains("Access Key 无效或已过期"));
        server.join().unwrap();
    }
}

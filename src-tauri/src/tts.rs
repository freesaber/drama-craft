use crate::{
    db::{self, TtsJobRecord},
    episodes::{self, DialogueLine},
    ffmpeg, lipsync, prefs,
    storage::{self, AppError, Result},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::{Local, SecondsFormat};
use reqwest::{header, Client};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io::Write, path::Path, time::Instant};
use uuid::Uuid;

fn now_iso() -> String {
    Local::now().to_rfc3339_opts(SecondsFormat::Secs, false)
}

pub fn line_audio_hash(
    text: &str,
    voice_ref: &str,
    speed: f64,
    emotion: &str,
    profile_id: &str,
    model: &str,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.trim().as_bytes());
    hasher.update(b"\0");
    hasher.update(voice_ref.trim().as_bytes());
    hasher.update(b"\0");
    hasher.update(format!("{speed:.3}").as_bytes());
    hasher.update(b"\0");
    hasher.update(emotion.trim().as_bytes());
    hasher.update(b"\0");
    hasher.update(profile_id.trim().as_bytes());
    hasher.update(b"\0");
    hasher.update(model.trim().as_bytes());
    format!("{:x}", hasher.finalize())
}

fn normalize_auth_header(platform: &str, authorization: &str) -> String {
    let trimmed = authorization.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if platform.eq_ignore_ascii_case("qianwen")
        && !trimmed.contains(char::is_whitespace)
        && !trimmed.to_ascii_lowercase().starts_with("bearer ")
    {
        return format!("Bearer {trimmed}");
    }
    trimmed.to_owned()
}

fn build_client(platform: &str, authorization: &str) -> Result<Client> {
    let mut headers = header::HeaderMap::new();
    let auth = normalize_auth_header(platform, authorization);
    if !auth.is_empty() {
        headers.insert(
            header::AUTHORIZATION,
            header::HeaderValue::from_str(&auth)
                .map_err(|_| AppError::new("config", "Authorization 内容无效"))?,
        );
    }
    Client::builder()
        .default_headers(headers)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| AppError::new("network", e.to_string()))
}

fn build_plain_download_client() -> Result<Client> {
    Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| AppError::new("network", e.to_string()))
}

fn looks_like_file_path(raw: &str) -> bool {
    let lower = raw.trim().to_ascii_lowercase();
    lower.contains('/')
        || lower.contains('\\')
        || lower.ends_with(".wav")
        || lower.ends_with(".mp3")
        || lower.ends_with(".flac")
        || lower.ends_with(".m4a")
        || lower.ends_with(".ogg")
}

fn normalize_qianwen_audio_url(raw: &str) -> Result<String> {
    let parsed = reqwest::Url::parse(raw.trim())
        .map_err(|_| AppError::new("api", "千问返回的音频地址无效"))?;
    let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
    let is_loopback = host == "127.0.0.1" || host == "localhost";
    if !is_loopback && parsed.scheme() == "http" {
        let mut upgraded = parsed.clone();
        let _ = upgraded.set_scheme("https");
        return Ok(upgraded.to_string());
    }
    if !matches!(parsed.scheme(), "https" | "http") || (!is_loopback && parsed.scheme() != "https")
    {
        return Err(AppError::new("api", "千问返回的音频地址须为 HTTPS"));
    }
    Ok(parsed.to_string())
}

fn resolve_query_url(template: &str, task_id: &str) -> String {
    let trimmed = template.trim();
    if trimmed.contains("{task_id}") {
        trimmed.replace("{task_id}", task_id)
    } else {
        format!("{}/{}", trimmed.trim_end_matches('/'), task_id)
    }
}

fn audio_data_uri(root: &Path, document: &str, reference: &str) -> Result<String> {
    let trimmed = reference.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Ok(trimmed.to_owned());
    }
    let media = storage::resolve_media(root, document, trimmed)?;
    let path = media
        .path
        .ok_or_else(|| AppError::new("media", format!("音色参考文件不存在：{trimmed}")))?;
    let p = Path::new(&path);
    let mime = match p
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "ogg" => "audio/ogg",
        "m4a" => "audio/mp4",
        _ => {
            return Err(AppError::new(
                "media",
                "音色参考仅支持 mp3/wav/flac/ogg/m4a",
            ))
        }
    };
    Ok(format!(
        "data:{mime};base64,{}",
        STANDARD.encode(fs::read(p)?)
    ))
}

fn extract_result_url(data: &Value) -> Option<String> {
    if let Some(u) = data
        .get("audio_url")
        .or_else(|| data.get("audioUrl"))
        .or_else(|| data.get("url"))
        .and_then(Value::as_str)
    {
        return Some(u.to_owned());
    }
    data.get("results")?
        .as_array()?
        .iter()
        .find(|item| {
            item.get("type").and_then(Value::as_str) == Some("audio")
                || matches!(
                    item.get("file_type").and_then(Value::as_str),
                    Some("wav" | "mp3" | "flac" | "m4a" | "ogg")
                )
        })?
        .get("url")?
        .as_str()
        .map(ToOwned::to_owned)
}

fn safe_extension(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "mp3" => "mp3",
        "flac" => "flac",
        "m4a" => "m4a",
        "ogg" => "ogg",
        _ => "wav",
    }
}

fn save_audio_bytes(
    root: &Path,
    dir_name: &str,
    shot_id: &str,
    line_id: &str,
    hash8: &str,
    ext: &str,
    bytes: &[u8],
) -> Result<String> {
    let (_, ep_dir) = episodes::resolve_episode_dir(root, dir_name)?;
    let voice_dir = ep_dir.join("配音");
    fs::create_dir_all(&voice_dir)?;
    let filename = format!("{shot_id}_{line_id}_{hash8}.{ext}");
    storage::validate_name(&filename)?;
    let target = voice_dir.join(&filename);
    let rel_from_root = format!("{}/{}/配音/{filename}", storage::EPISODES_DIR, dir_name);
    let _ = storage::safe_relative_path(root, &rel_from_root, false, false)?;
    storage::atomic_write(&target, bytes, false)?;
    Ok(format!("配音/{filename}"))
}

async fn download_audio_bytes(client: &Client, url: &str) -> Result<Vec<u8>> {
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| AppError::new("network", e.to_string()))?;
    if !resp.status().is_success() {
        return Err(AppError::new(
            "download",
            format!("音频下载失败：{}", resp.status()),
        ));
    }
    let mut out = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| AppError::new("download", e.to_string()))?
    {
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

fn finalize_line_audio(
    root: &Path,
    dir_name: &str,
    shot_id: &str,
    line_id: &str,
    audio_rel: &str,
    fps: u32,
) -> (Option<f64>, Option<String>) {
    let Ok((_, ep_dir)) = episodes::resolve_episode_dir(root, dir_name) else {
        return (None, None);
    };
    let abs = ep_dir.join(audio_rel);
    let duration = ffmpeg::probe_duration(&abs)
        .ok()
        .map(|d| (d * 1000.0).round() / 1000.0);
    let lip_sync = lipsync::generate_sidecar(root, &ep_dir, audio_rel, fps).ok();
    let _ = (shot_id, line_id);
    (duration, lip_sync)
}

fn apply_tts_to_manifest_line(
    root: &Path,
    dir_name: &str,
    shot_id: &str,
    line_id: &str,
    audio_file: Option<String>,
    audio_hash: &str,
    duration_sec: Option<f64>,
    lip_sync_file: Option<String>,
    status: &str,
) -> Result<()> {
    let (dn, mut manifest) = episodes::read_manifest(root, dir_name)?;
    if let Some(shot) = manifest.shots.iter_mut().find(|s| s.id == shot_id) {
        if let Some(line) = shot.lines.iter_mut().find(|l| l.line_id == line_id) {
            if let Some(f) = audio_file {
                line.audio_file = Some(f);
            }
            line.audio_hash = Some(audio_hash.to_owned());
            if duration_sec.is_some() {
                line.duration_sec = duration_sec;
            }
            if lip_sync_file.is_some() {
                line.lip_sync_file = lip_sync_file;
            }
            line.tts_status = status.to_owned();
        }
        episodes::recalculate_shot_timing(shot, &manifest.defaults);
        episodes::write_manifest(root, &dn, manifest)?;
    }
    Ok(())
}

pub struct SynthesizeLineRequest<'a> {
    pub episode: &'a str,
    pub shot_id: &'a str,
    pub line: &'a DialogueLine,
    pub voice_ref: &'a str,
    pub voice_id: &'a str,
    pub route_selector: Option<&'a str>,
    pub fps: u32,
    pub force: bool,
}

pub async fn synthesize_line(
    root: &Path,
    prefs: &prefs::Preferences,
    req: SynthesizeLineRequest<'_>,
) -> Result<TtsJobRecord> {
    let (dir_name, _) = episodes::read_manifest(root, req.episode)?;
    let (_, ep_dir) = episodes::resolve_episode_dir(root, &dir_name)?;
    let doc_rel = episodes::document_rel_path(&dir_name);
    let text = req.line.text.trim();
    if text.is_empty() || text.chars().count() > 2048 {
        return Err(AppError::new("input", "台词须为 1—2048 个字符"));
    }

    let resolved = prefs::resolve_tts_route(prefs, req.route_selector)?;
    let profile = &resolved.profile;
    let effective_voice_key = if profile.platform_type.eq_ignore_ascii_case("qianwen") {
        let candidate = if !req.voice_id.trim().is_empty() {
            req.voice_id.trim()
        } else {
            req.voice_ref.trim()
        };
        if candidate.is_empty() || looks_like_file_path(candidate) {
            return Err(AppError::new(
                "input",
                "千问 TTS 需在角色资产 voice.voiceId 或台词 voiceOverride 中指定官方音色 ID（如 longanhuan_v3.1）",
            ));
        }
        candidate.to_owned()
    } else if !req.voice_id.trim().is_empty() && req.voice_ref.trim().is_empty() {
        req.voice_id.trim().to_owned()
    } else {
        req.voice_ref.trim().to_owned()
    };
    let hash = line_audio_hash(
        text,
        &effective_voice_key,
        req.line.speed,
        &req.line.emotion,
        &profile.id,
        &profile.model,
    );
    let hash8 = &hash[..8.min(hash.len())];

    // Cache hit: avoid redundant TTS API calls when text + voice + params are unchanged.
    if !req.force {
        if let Some(existing_rel) = req.line.audio_file.as_deref().filter(|s| !s.is_empty()) {
            if req.line.audio_hash.as_deref() == Some(hash.as_str())
                && ep_dir.join(existing_rel).is_file()
            {
                let (dur, lip) = match (req.line.duration_sec, req.line.lip_sync_file.clone()) {
                    (Some(d), Some(l)) if ep_dir.join(&l).is_file() => (Some(d), Some(l)),
                    _ => finalize_line_audio(
                        root,
                        &dir_name,
                        req.shot_id,
                        &req.line.line_id,
                        existing_rel,
                        req.fps,
                    ),
                };
                let stamp = now_iso();
                let rec = TtsJobRecord {
                    task_id: format!("cache-{}", Uuid::new_v4().simple()),
                    document: doc_rel,
                    shot_id: req.shot_id.to_owned(),
                    line_id: req.line.line_id.clone(),
                    character_id: req.line.character_id.clone(),
                    speaker: req.line.speaker.clone(),
                    text: text.to_owned(),
                    text_hash: hash.clone(),
                    provider_id: Some(profile.provider_id.clone()),
                    profile_id: Some(profile.id.clone()),
                    platform: Some(profile.platform_type.clone()),
                    model: Some(profile.model.clone()),
                    voice_ref: req.voice_ref.to_owned(),
                    submit_url: None,
                    status: "completed".into(),
                    remote_url: None,
                    local_file: Some(existing_rel.to_owned()),
                    duration_sec: dur,
                    lip_sync_file: lip.clone(),
                    elapsed_ms: Some(0),
                    error: None,
                    created_at: stamp.clone(),
                    updated_at: stamp,
                };
                let _ = apply_tts_to_manifest_line(
                    root,
                    &dir_name,
                    req.shot_id,
                    &req.line.line_id,
                    Some(existing_rel.to_owned()),
                    &hash,
                    dur,
                    lip,
                    "completed",
                );
                return Ok(rec);
            }
        }
        if let Some(cached) = db::find_cached_tts_job(root, &doc_rel, &hash)? {
            if let Some(local_rel) = cached.local_file.as_deref() {
                if ep_dir.join(local_rel).is_file() {
                    let (dur, lip) = match (cached.duration_sec, cached.lip_sync_file.clone()) {
                        (Some(d), Some(l)) if ep_dir.join(&l).is_file() => (Some(d), Some(l)),
                        _ => finalize_line_audio(
                            root,
                            &dir_name,
                            req.shot_id,
                            &req.line.line_id,
                            local_rel,
                            req.fps,
                        ),
                    };
                    let _ = apply_tts_to_manifest_line(
                        root,
                        &dir_name,
                        req.shot_id,
                        &req.line.line_id,
                        Some(local_rel.to_owned()),
                        &hash,
                        dur,
                        lip,
                        "completed",
                    );
                    return Ok(cached);
                }
            }
        }
    }

    if !profile.is_executable() {
        let status = profile.adapter_status();
        let msg = if status == "missing_endpoint" {
            format!("TTS 路由「{}」尚未填写 submitUrl 接口地址", profile.name)
        } else {
            format!(
                "TTS 路由「{}」（{}）已保存账号与模型配置，但当前版本尚未内置该平台 TTS HTTP 协议适配器；可先改用 AutoDL IndexTTS2 或通用 HTTP（custom）TTS 接口，或待对接该平台契约后启用。",
                profile.name,
                crate::settings::platform_label(&profile.platform_type)
            )
        };
        return Err(AppError::new("unsupported", msg));
    }

    let started = Instant::now();
    let client = build_client(&profile.platform_type, &resolved.authorization)?;
    let is_qianwen = profile.platform_type.eq_ignore_ascii_case("qianwen");
    let voice_payload = if is_qianwen || req.voice_ref.trim().is_empty() {
        String::new()
    } else {
        audio_data_uri(root, &doc_rel, req.voice_ref)?
    };

    let body = if is_qianwen {
        let model = if profile.model.trim().is_empty() {
            "qwen-audio-3.1-tts-plus"
        } else {
            profile.model.trim()
        };
        let mut input = json!({
            "voice": effective_voice_key,
            "text": text,
            "format": "wav",
            "sample_rate": 48000,
            "rate": req.line.speed,
            "seed": 42,
        });
        if !req.line.emotion.trim().is_empty() {
            input["instruction"] = json!(req.line.emotion.trim());
        }
        json!({
            "model": model,
            "input": input,
        })
    } else if profile.platform_type.eq_ignore_ascii_case("autodl") {
        if voice_payload.is_empty() {
            return Err(AppError::new(
                "input",
                "AutoDL IndexTTS2 需要绑定角色音色参考音频",
            ));
        }
        json!({
            "emo_sad": 0.0,
            "emo_calm": 0.3,
            "emo_angry": 0.0,
            "emo_happy": 0.5,
            "emo_afraid": 0.0,
            "emo_random": false,
            "prompt_text": text,
            "emo_disgusted": 0.0,
            "emo_ref_audio": voice_payload,
            "emo_surprised": "0",
            "prompt_simple": voice_payload,
            "emo_melancholic": 0.0,
            "emo_control_method": "与音色参考音频相同"
        })
    } else {
        json!({
            "model": profile.model,
            "text": text,
            "speaker": req.line.speaker,
            "voice": if !req.voice_id.trim().is_empty() { req.voice_id.trim() } else { req.voice_ref.trim() },
            "voice_audio": voice_payload,
            "speed": req.line.speed,
            "emotion": req.line.emotion,
        })
    };

    let resp = client
        .post(profile.submit_url.trim())
        .json(&body)
        .send()
        .await
        .map_err(|e| AppError::new("network", e.to_string()))?;
    let http_status = resp.status();
    let content_type = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();

    // Direct synchronous binary audio response (common in custom/local TTS servers).
    if http_status.is_success() && content_type.starts_with("audio/") {
        let ext = if content_type.contains("mpeg") || content_type.contains("mp3") {
            "mp3"
        } else if content_type.contains("flac") {
            "flac"
        } else if content_type.contains("ogg") {
            "ogg"
        } else {
            "wav"
        };
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| AppError::new("network", e.to_string()))?;
        let local_rel = save_audio_bytes(
            root,
            &dir_name,
            req.shot_id,
            &req.line.line_id,
            hash8,
            ext,
            &bytes,
        )?;
        let (duration, lip_sync) = finalize_line_audio(
            root,
            &dir_name,
            req.shot_id,
            &req.line.line_id,
            &local_rel,
            req.fps,
        );
        let stamp = now_iso();
        let rec = TtsJobRecord {
            task_id: format!("tts-{}", Uuid::new_v4().simple()),
            document: doc_rel,
            shot_id: req.shot_id.to_owned(),
            line_id: req.line.line_id.clone(),
            character_id: req.line.character_id.clone(),
            speaker: req.line.speaker.clone(),
            text: text.to_owned(),
            text_hash: hash.clone(),
            provider_id: Some(profile.provider_id.clone()),
            profile_id: Some(profile.id.clone()),
            platform: Some(profile.platform_type.clone()),
            model: Some(profile.model.clone()),
            voice_ref: req.voice_ref.to_owned(),
            submit_url: Some(profile.submit_url.clone()),
            status: "completed".into(),
            remote_url: None,
            local_file: Some(local_rel.clone()),
            duration_sec: duration,
            lip_sync_file: lip_sync.clone(),
            elapsed_ms: Some(started.elapsed().as_millis() as u64),
            error: None,
            created_at: stamp.clone(),
            updated_at: stamp,
        };
        db::insert_tts_job(root, &rec)?;
        apply_tts_to_manifest_line(
            root,
            &dir_name,
            req.shot_id,
            &req.line.line_id,
            Some(local_rel),
            &hash,
            duration,
            lip_sync,
            "completed",
        )?;
        return Ok(rec);
    }

    let raw_text = resp
        .text()
        .await
        .map_err(|e| AppError::new("network", e.to_string()))?;
    if !http_status.is_success() {
        return Err(AppError::new(
            "api",
            format!("TTS API 返回 {http_status}：{raw_text}"),
        ));
    }
    let value: Value = serde_json::from_str(&raw_text)
        .map_err(|_| AppError::new("api", format!("TTS API 返回非 JSON：{raw_text}")))?;
    let code = value
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !code.is_empty() && !code.eq_ignore_ascii_case("success") {
        return Err(AppError::new(
            "api",
            value
                .get("message")
                .or_else(|| value.get("msg"))
                .and_then(Value::as_str)
                .unwrap_or(code),
        ));
    }

    // Qianwen SpeechSynthesizer returns `output.audio.url` synchronously; download without leaking Bearer token.
    if is_qianwen {
        let raw_audio_url = value
            .get("output")
            .and_then(|o| o.get("audio"))
            .and_then(|a| a.get("url"))
            .and_then(Value::as_str)
            .ok_or_else(|| {
                AppError::new(
                    "api",
                    format!("千问 TTS 响应缺少 output.audio.url：{raw_text}"),
                )
            })?;
        let audio_url = normalize_qianwen_audio_url(raw_audio_url)?;
        let dl_client = build_plain_download_client()?;
        let bytes = download_audio_bytes(&dl_client, &audio_url).await?;
        let local_rel = save_audio_bytes(
            root,
            &dir_name,
            req.shot_id,
            &req.line.line_id,
            hash8,
            "wav",
            &bytes,
        )?;
        let (duration, lip_sync) = finalize_line_audio(
            root,
            &dir_name,
            req.shot_id,
            &req.line.line_id,
            &local_rel,
            req.fps,
        );
        let task_id = value
            .get("request_id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("qwen-{}", Uuid::new_v4().simple()));
        let stamp = now_iso();
        let rec = TtsJobRecord {
            task_id,
            document: doc_rel,
            shot_id: req.shot_id.to_owned(),
            line_id: req.line.line_id.clone(),
            character_id: req.line.character_id.clone(),
            speaker: req.line.speaker.clone(),
            text: text.to_owned(),
            text_hash: hash.clone(),
            provider_id: Some(profile.provider_id.clone()),
            profile_id: Some(profile.id.clone()),
            platform: Some(profile.platform_type.clone()),
            model: Some(profile.model.clone()),
            voice_ref: effective_voice_key,
            submit_url: Some(profile.submit_url.clone()),
            status: "completed".into(),
            remote_url: Some(audio_url),
            local_file: Some(local_rel.clone()),
            duration_sec: duration,
            lip_sync_file: lip_sync.clone(),
            elapsed_ms: Some(started.elapsed().as_millis() as u64),
            error: None,
            created_at: stamp.clone(),
            updated_at: stamp,
        };
        db::insert_tts_job(root, &rec)?;
        apply_tts_to_manifest_line(
            root,
            &dir_name,
            req.shot_id,
            &req.line.line_id,
            Some(local_rel),
            &hash,
            duration,
            lip_sync,
            "completed",
        )?;
        return Ok(rec);
    }

    let data = value.get("data").unwrap_or(&value);

    // Inline base64 audio payload
    if let Some(b64) = data
        .get("audio_base64")
        .or_else(|| data.get("audioBase64"))
        .and_then(Value::as_str)
    {
        let clean = b64.split_once(',').map(|(_, rest)| rest).unwrap_or(b64);
        let bytes = STANDARD
            .decode(clean.trim())
            .map_err(|e| AppError::new("api", format!("音频 Base64 解码失败：{e}")))?;
        let ext = safe_extension(data.get("format").and_then(Value::as_str).unwrap_or("wav"));
        let local_rel = save_audio_bytes(
            root,
            &dir_name,
            req.shot_id,
            &req.line.line_id,
            hash8,
            ext,
            &bytes,
        )?;
        let (duration, lip_sync) = finalize_line_audio(
            root,
            &dir_name,
            req.shot_id,
            &req.line.line_id,
            &local_rel,
            req.fps,
        );
        let stamp = now_iso();
        let rec = TtsJobRecord {
            task_id: format!("tts-{}", Uuid::new_v4().simple()),
            document: doc_rel,
            shot_id: req.shot_id.to_owned(),
            line_id: req.line.line_id.clone(),
            character_id: req.line.character_id.clone(),
            speaker: req.line.speaker.clone(),
            text: text.to_owned(),
            text_hash: hash.clone(),
            provider_id: Some(profile.provider_id.clone()),
            profile_id: Some(profile.id.clone()),
            platform: Some(profile.platform_type.clone()),
            model: Some(profile.model.clone()),
            voice_ref: req.voice_ref.to_owned(),
            submit_url: Some(profile.submit_url.clone()),
            status: "completed".into(),
            remote_url: None,
            local_file: Some(local_rel.clone()),
            duration_sec: duration,
            lip_sync_file: lip_sync.clone(),
            elapsed_ms: Some(started.elapsed().as_millis() as u64),
            error: None,
            created_at: stamp.clone(),
            updated_at: stamp,
        };
        db::insert_tts_job(root, &rec)?;
        apply_tts_to_manifest_line(
            root,
            &dir_name,
            req.shot_id,
            &req.line.line_id,
            Some(local_rel),
            &hash,
            duration,
            lip_sync,
            "completed",
        )?;
        return Ok(rec);
    }

    let task_id = data
        .get("task_id")
        .or_else(|| data.get("taskId"))
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("tts-{}", Uuid::new_v4().simple()));
    let status = data
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("submitted")
        .to_owned();
    let remote_url = extract_result_url(data);

    let stamp = now_iso();
    let rec = TtsJobRecord {
        task_id: task_id.clone(),
        document: doc_rel,
        shot_id: req.shot_id.to_owned(),
        line_id: req.line.line_id.clone(),
        character_id: req.line.character_id.clone(),
        speaker: req.line.speaker.clone(),
        text: text.to_owned(),
        text_hash: hash.clone(),
        provider_id: Some(profile.provider_id.clone()),
        profile_id: Some(profile.id.clone()),
        platform: Some(profile.platform_type.clone()),
        model: Some(profile.model.clone()),
        voice_ref: req.voice_ref.to_owned(),
        submit_url: Some(profile.submit_url.clone()),
        status: status.clone(),
        remote_url: remote_url.clone(),
        local_file: None,
        duration_sec: None,
        lip_sync_file: None,
        elapsed_ms: Some(started.elapsed().as_millis() as u64),
        error: None,
        created_at: stamp.clone(),
        updated_at: stamp,
    };
    db::insert_tts_job(root, &rec)?;
    apply_tts_to_manifest_line(
        root,
        &dir_name,
        req.shot_id,
        &req.line.line_id,
        None,
        &hash,
        None,
        None,
        "running",
    )?;

    if matches!(
        status.to_ascii_lowercase().as_str(),
        "completed" | "success" | "succeeded"
    ) || remote_url.is_some()
    {
        return poll_job(root, prefs, &task_id, req.fps).await;
    }
    Ok(rec)
}

pub async fn poll_job(
    root: &Path,
    prefs: &prefs::Preferences,
    task_id: &str,
    fps: u32,
) -> Result<TtsJobRecord> {
    let mut rec = db::get_tts_job(root, task_id)?;
    if rec.status == "completed" && rec.local_file.is_some() {
        return Ok(rec);
    }
    let dir_name = episodes::episode_selector_from_document(&rec.document)
        .ok_or_else(|| AppError::new("tts", "TTS 任务缺少分集归属"))?
        .to_owned();
    let resolved = prefs::resolve_tts_route(prefs, rec.profile_id.as_deref())?;
    let client = build_client(&resolved.profile.platform_type, &resolved.authorization)?;

    let mut remote_url = rec.remote_url.clone();
    let mut ext = "wav";
    let mut status = rec.status.clone();
    let mut error = rec.error.clone();

    if remote_url.is_none()
        || !matches!(
            status.to_ascii_lowercase().as_str(),
            "completed" | "success" | "succeeded"
        )
    {
        if resolved.profile.query_url.trim().is_empty() {
            return Err(AppError::new(
                "config",
                "该 TTS 路由未配置查询地址 queryUrl",
            ));
        }
        let endpoint = resolve_query_url(&resolved.profile.query_url, task_id);
        let resp = client
            .get(&endpoint)
            .send()
            .await
            .map_err(|e| AppError::new("network", e.to_string()))?;
        let http_status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| AppError::new("network", e.to_string()))?;
        if !http_status.is_success() {
            return Err(AppError::new(
                "api",
                format!("TTS 查询返回 {http_status}：{text}"),
            ));
        }
        let value: Value = serde_json::from_str(&text)
            .map_err(|_| AppError::new("api", format!("TTS 查询返回非 JSON：{text}")))?;
        let data = value.get("data").unwrap_or(&value);
        status = data
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("processing")
            .to_owned();
        if let Some(u) = extract_result_url(data) {
            remote_url = Some(u);
        }
        if let Some(ft) = data
            .get("results")
            .and_then(Value::as_array)
            .and_then(|arr| {
                arr.iter()
                    .find(|i| i.get("url").and_then(Value::as_str) == remote_url.as_deref())
            })
            .and_then(|i| i.get("file_type"))
            .and_then(Value::as_str)
        {
            ext = safe_extension(ft);
        }
        if matches!(
            status.to_ascii_lowercase().as_str(),
            "failed" | "error" | "cancelled"
        ) {
            error = Some(
                value
                    .get("msg")
                    .or_else(|| data.get("error"))
                    .and_then(Value::as_str)
                    .unwrap_or("TTS 合成失败")
                    .to_owned(),
            );
        }
    }

    let completed = matches!(
        status.to_ascii_lowercase().as_str(),
        "completed" | "success" | "succeeded"
    );
    if completed && rec.local_file.is_none() {
        let Some(url) = remote_url.as_deref() else {
            rec.status = "download_failed".into();
            rec.error = Some("任务已完成但缺少音频 URL".into());
            rec.updated_at = now_iso();
            db::insert_tts_job(root, &rec)?;
            return Ok(rec);
        };
        match download_audio_bytes(&client, url).await {
            Ok(bytes) => {
                let hash8 = &rec.text_hash[..8.min(rec.text_hash.len())];
                let local_rel = save_audio_bytes(
                    root,
                    &dir_name,
                    &rec.shot_id,
                    &rec.line_id,
                    hash8,
                    ext,
                    &bytes,
                )?;
                let (dur, lip) = finalize_line_audio(
                    root,
                    &dir_name,
                    &rec.shot_id,
                    &rec.line_id,
                    &local_rel,
                    fps,
                );
                rec.local_file = Some(local_rel.clone());
                rec.duration_sec = dur;
                rec.lip_sync_file = lip.clone();
                rec.status = "completed".into();
                rec.error = None;
                let _ = apply_tts_to_manifest_line(
                    root,
                    &dir_name,
                    &rec.shot_id,
                    &rec.line_id,
                    Some(local_rel),
                    &rec.text_hash,
                    dur,
                    lip,
                    "completed",
                );
            }
            Err(e) => {
                rec.status = "download_failed".into();
                rec.error = Some(e.message);
            }
        }
    } else {
        rec.status = status;
        rec.error = error;
    }

    rec.remote_url = remote_url;
    rec.updated_at = now_iso();
    db::insert_tts_job(root, &rec)?;
    Ok(rec)
}

/// Write a local WAV/MP3 dry stem directly as a line's audio (manual import fallback).
pub fn import_line_audio(
    root: &Path,
    episode: &str,
    shot_id: &str,
    line_id: &str,
    source_path: &Path,
) -> Result<TtsJobRecord> {
    if !source_path.is_file() {
        return Err(AppError::new("media", "所选音频文件不存在"));
    }
    let (dir_name, manifest) = episodes::read_manifest(root, episode)?;
    let shot = manifest
        .shots
        .iter()
        .find(|s| s.id == shot_id)
        .ok_or_else(|| AppError::new("input", format!("未找到分镜：{shot_id}")))?;
    let line = shot
        .lines
        .iter()
        .find(|l| l.line_id == line_id)
        .ok_or_else(|| AppError::new("input", format!("未找到台词：{line_id}")))?;
    let ext = safe_extension(
        source_path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("wav"),
    );
    let mut temp = Vec::new();
    fs::File::open(source_path)?
        .take_bytes_into(&mut temp)
        .map_err(AppError::from)?;
    let hash = line_audio_hash(
        &line.text,
        "manual",
        line.speed,
        &line.emotion,
        "manual",
        "import",
    );
    let hash8 = &hash[..8];
    let local_rel = save_audio_bytes(root, &dir_name, shot_id, line_id, hash8, ext, &temp)?;
    let (dur, lip) = finalize_line_audio(
        root,
        &dir_name,
        shot_id,
        line_id,
        &local_rel,
        shot.timing.fps,
    );
    let stamp = now_iso();
    let rec = TtsJobRecord {
        task_id: format!("import-{}", Uuid::new_v4().simple()),
        document: episodes::document_rel_path(&dir_name),
        shot_id: shot_id.to_owned(),
        line_id: line_id.to_owned(),
        character_id: line.character_id.clone(),
        speaker: line.speaker.clone(),
        text: line.text.clone(),
        text_hash: hash.clone(),
        provider_id: None,
        profile_id: None,
        platform: Some("manual".into()),
        model: Some("import".into()),
        voice_ref: String::new(),
        submit_url: None,
        status: "completed".into(),
        remote_url: None,
        local_file: Some(local_rel.clone()),
        duration_sec: dur,
        lip_sync_file: lip.clone(),
        elapsed_ms: Some(0),
        error: None,
        created_at: stamp.clone(),
        updated_at: stamp,
    };
    db::insert_tts_job(root, &rec)?;
    apply_tts_to_manifest_line(
        root,
        &dir_name,
        shot_id,
        line_id,
        Some(local_rel),
        &hash,
        dur,
        lip,
        "completed",
    )?;
    Ok(rec)
}

trait ReadAllExt: std::io::Read {
    fn take_bytes_into(&mut self, buf: &mut Vec<u8>) -> std::io::Result<usize> {
        let mut chunk = [0_u8; 8192];
        let mut total = 0;
        loop {
            let n = self.read(&mut chunk)?;
            if n == 0 {
                break;
            }
            buf.write_all(&chunk[..n])?;
            total += n;
        }
        Ok(total)
    }
}
impl<T: std::io::Read> ReadAllExt for T {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        episodes::{DialogueLine, ShotPatch},
        settings::{ApiProfile, Configuration, PlatformAccount},
    };
    use std::{
        io::{Read, Write},
        net::{TcpListener, TcpStream},
        thread,
    };
    use tempfile::tempdir;

    fn read_http(stream: &mut TcpStream) -> String {
        let mut bytes = Vec::new();
        let mut buf = [0_u8; 4096];
        loop {
            let n = stream.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            bytes.extend_from_slice(&buf[..n]);
            if let Some(split) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&bytes[..split + 4]);
                let len = head
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length: ")
                            .map(str::to_owned)
                    })
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(0);
                if bytes.len() >= split + 4 + len {
                    break;
                }
            }
        }
        String::from_utf8(bytes).unwrap()
    }

    fn write_http(stream: &mut TcpStream, content_type: &str, body: &[u8]) {
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .unwrap();
        stream.write_all(body).unwrap();
    }

    #[test]
    fn synthesizes_custom_sync_tts_and_caches_subsequent_calls() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let req = read_http(&mut s);
            assert!(req.starts_with("POST /tts "));
            assert!(req
                .to_ascii_lowercase()
                .contains("authorization: bearer k1"));
            write_http(&mut s, "audio/wav", b"RIFFfakewav");
        });

        let dir = tempdir().unwrap();
        let root = storage::create_project(dir.path(), "TTS测试", None, None, None).unwrap();
        episodes::init_episode(&root, "0001", "试音").unwrap();
        let line = DialogueLine {
            line_id: "L01".into(),
            character_id: "CHAR_QINMO".into(),
            speaker: "秦墨".into(),
            text: "封绳已经断了。".into(),
            voice_override: None,
            speed: 1.0,
            emotion: String::new(),
            pause_after_sec: 0.25,
            start_offset_sec: 0.0,
            audio_file: None,
            audio_hash: None,
            duration_sec: None,
            lip_sync_file: None,
            tts_status: "pending".into(),
        };
        episodes::upsert_shot(
            &root,
            "0001",
            "S0001",
            ShotPatch {
                title: Some("开场".into()),
                lines: Some(vec![line.clone()]),
                ..Default::default()
            },
        )
        .unwrap();

        let prov_id = Uuid::new_v4().to_string();
        let route_id = Uuid::new_v4().to_string();
        let mut p = prefs::Preferences::default();
        p.api_configuration = Configuration {
            schema_version: 3,
            providers: vec![PlatformAccount {
                id: prov_id.clone(),
                name: "本地/自定义 TTS".into(),
                platform: "custom".into(),
                base_url: format!("http://{addr}"),
                ..Default::default()
            }],
            profiles: vec![ApiProfile {
                id: route_id.clone(),
                name: "默认 TTS".into(),
                platform_type: "custom".into(),
                modality: "tts".into(),
                provider_id: prov_id.clone(),
                submit_url: format!("http://{addr}/tts"),
                ..Default::default()
            }],
            default_tts_route_id: route_id,
            default_render_route_id: String::new(),
        };
        p.provider_authorizations
            .insert(prov_id, "Bearer k1".into());

        let first = tauri::async_runtime::block_on(synthesize_line(
            &root,
            &p,
            SynthesizeLineRequest {
                episode: "0001",
                shot_id: "S0001",
                line: &line,
                voice_ref: "",
                voice_id: "",
                route_selector: None,
                fps: 24,
                force: false,
            },
        ))
        .unwrap();
        assert_eq!(first.status, "completed");
        let saved = first.local_file.unwrap();
        assert!(root.join("episodes/0001-试音").join(&saved).is_file());

        // Second call with same hash hits cache without calling HTTP server again.
        let (_, manifest) = episodes::read_manifest(&root, "0001").unwrap();
        let updated_line = manifest.shots[0].lines[0].clone();
        let cached = tauri::async_runtime::block_on(synthesize_line(
            &root,
            &p,
            SynthesizeLineRequest {
                episode: "0001",
                shot_id: "S0001",
                line: &updated_line,
                voice_ref: "",
                voice_id: "",
                route_selector: None,
                fps: 24,
                force: false,
            },
        ))
        .unwrap();
        assert!(cached.task_id.starts_with("cache-"));
        server.join().unwrap();
    }

    #[test]
    fn synthesizes_qianwen_tts_and_downloads_audio_without_leaking_auth() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let audio_url = format!("http://{addr}/oss/clip.wav");
        let audio_url_resp = audio_url.clone();
        let server = thread::spawn(move || {
            // Request 1: SpeechSynthesizer POST with auto-prefixed Bearer auth
            let (mut s1, _) = listener.accept().unwrap();
            let req1 = read_http(&mut s1);
            assert!(req1.starts_with("POST /services/audio/tts/SpeechSynthesizer "));
            assert!(req1
                .to_ascii_lowercase()
                .contains("authorization: bearer sk-test-qwen-key"));
            assert!(req1.contains("qwen-audio-3.1-tts-plus"));
            assert!(req1.contains("longanhuan_v3.1"));
            assert!(req1.contains("沉稳克制"));
            let resp_json = json!({
                "request_id": "req-qwen-001",
                "usage": { "characters": 6, "input_tokens": 20, "output_tokens": 40 },
                "output": { "audio": { "url": audio_url_resp } }
            })
            .to_string();
            write_http(&mut s1, "application/json", resp_json.as_bytes());

            // Request 2: OSS audio GET must NOT carry the Bearer Authorization header
            let (mut s2, _) = listener.accept().unwrap();
            let req2 = read_http(&mut s2);
            assert!(req2.starts_with("GET /oss/clip.wav "));
            assert!(!req2.to_ascii_lowercase().contains("authorization:"));
            write_http(&mut s2, "audio/wav", b"RIFFfakeqwenwav");
        });

        let dir = tempdir().unwrap();
        let root = storage::create_project(dir.path(), "千问试音", None, None, None).unwrap();
        episodes::init_episode(&root, "0001", "试音").unwrap();
        let line = DialogueLine {
            line_id: "L01".into(),
            character_id: "CHAR_QINMO".into(),
            speaker: "秦墨".into(),
            text: "封绳已经断了。".into(),
            voice_override: None,
            speed: 1.0,
            emotion: "沉稳克制".into(),
            pause_after_sec: 0.25,
            start_offset_sec: 0.0,
            audio_file: None,
            audio_hash: None,
            duration_sec: None,
            lip_sync_file: None,
            tts_status: "pending".into(),
        };
        episodes::upsert_shot(
            &root,
            "0001",
            "S0001",
            ShotPatch {
                title: Some("开场".into()),
                lines: Some(vec![line.clone()]),
                ..Default::default()
            },
        )
        .unwrap();

        let prov_id = Uuid::new_v4().to_string();
        let route_id = Uuid::new_v4().to_string();
        let mut p = prefs::Preferences::default();
        p.api_configuration = Configuration {
            schema_version: 3,
            providers: vec![PlatformAccount {
                id: prov_id.clone(),
                name: "千问账号".into(),
                platform: "qianwen".into(),
                base_url: format!("http://{addr}"),
                ..Default::default()
            }],
            profiles: vec![ApiProfile {
                id: route_id.clone(),
                name: "千问 TTS".into(),
                platform_type: "qianwen".into(),
                modality: "tts".into(),
                provider_id: prov_id.clone(),
                model: "qwen-audio-3.1-tts-plus".into(),
                submit_url: format!("http://{addr}/services/audio/tts/SpeechSynthesizer"),
                ..Default::default()
            }],
            default_tts_route_id: route_id,
            default_render_route_id: String::new(),
        };
        // Store bare key without "Bearer " prefix to verify auto-normalization.
        p.provider_authorizations
            .insert(prov_id, "sk-test-qwen-key".into());

        let first = tauri::async_runtime::block_on(synthesize_line(
            &root,
            &p,
            SynthesizeLineRequest {
                episode: "0001",
                shot_id: "S0001",
                line: &line,
                voice_ref: "公共素材/音色/秦墨.mp3",
                voice_id: "longanhuan_v3.1",
                route_selector: None,
                fps: 24,
                force: false,
            },
        ))
        .unwrap();
        assert_eq!(first.task_id, "req-qwen-001");
        assert_eq!(first.status, "completed");
        let saved = first.local_file.unwrap();
        assert!(root.join("episodes/0001-试音").join(&saved).is_file());

        // Second call hits hash cache without touching the mock server again.
        let (_, manifest) = episodes::read_manifest(&root, "0001").unwrap();
        let updated_line = manifest.shots[0].lines[0].clone();
        let cached = tauri::async_runtime::block_on(synthesize_line(
            &root,
            &p,
            SynthesizeLineRequest {
                episode: "0001",
                shot_id: "S0001",
                line: &updated_line,
                voice_ref: "公共素材/音色/秦墨.mp3",
                voice_id: "longanhuan_v3.1",
                route_selector: None,
                fps: 24,
                force: false,
            },
        ))
        .unwrap();
        assert!(cached.task_id.starts_with("cache-"));
        server.join().unwrap();
    }
}

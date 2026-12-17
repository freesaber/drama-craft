use crate::storage::{self, AppError, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::{Local, SecondsFormat};
use reqwest::{header, Client};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
};

const DATABASE_NAME: &str = "generations.sqlite3";

fn default_platform_type() -> String {
    "autodl".into()
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationSettings {
    pub profile_id: String,
    #[serde(default)]
    pub provider_id: String,
    #[serde(default = "default_platform_type")]
    pub platform_type: String,
    pub submit_url: String,
    pub query_url: String,
    #[serde(default)]
    pub upload_url: String,
    pub resolutions: Vec<String>,
    #[serde(default)]
    pub model: String,
    #[serde(default = "default_true")]
    pub audio: bool,
    #[serde(default)]
    pub watermark: bool,
    #[serde(default)]
    pub prompt_extend: bool,
    pub authorization: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderBinding {
    pub profile_id: String,
    pub submit_url: String,
}

impl GenerationSettings {
    pub fn binding(&self) -> ProviderBinding {
        ProviderBinding {
            profile_id: self.profile_id.clone(),
            submit_url: self.submit_url.clone(),
        }
    }

    pub fn is_qianwen(&self) -> bool {
        self.platform_type.eq_ignore_ascii_case("qianwen")
    }

    pub fn is_xiaoyunque(&self) -> bool {
        self.platform_type.eq_ignore_ascii_case("xiaoyunque")
    }
}

pub(crate) fn read_binding(
    row: &rusqlite::Row<'_>,
    index: usize,
) -> rusqlite::Result<Option<ProviderBinding>> {
    Ok(row
        .get::<_, Option<String>>(index)?
        .zip(row.get(index + 1)?)
        .map(|(profile_id, submit_url)| ProviderBinding {
            profile_id,
            submit_url,
        }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationInput {
    pub document: String,
    pub shot_id: String,
    pub prompt: String,
    pub duration: i16,
    pub resolution: String,
    pub seed: Option<i64>,
    pub image_refs: Vec<String>,
    pub audio_refs: Vec<String>,
    #[serde(default)]
    pub task_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationRecord {
    pub task_id: String,
    pub document: String,
    pub shot_id: String,
    pub status: String,
    pub prompt: String,
    pub duration: i16,
    pub resolution: String,
    pub seed: Option<i64>,
    pub image_refs: Vec<String>,
    pub audio_refs: Vec<String>,
    pub remote_url: Option<String>,
    pub local_file: Option<String>,
    pub error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub provider: Option<ProviderBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

pub(crate) fn open_database(root: &Path) -> Result<Connection> {
    let dir = root.join(".drama-craft");
    fs::create_dir_all(&dir)?;
    let connection = Connection::open(dir.join(DATABASE_NAME))
        .map_err(|e| AppError::new("database", e.to_string()))?;
    connection
        .execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA busy_timeout=5000;
             CREATE TABLE IF NOT EXISTS generations (
               task_id TEXT PRIMARY KEY,
               document TEXT NOT NULL,
               shot_id TEXT NOT NULL,
               status TEXT NOT NULL,
               prompt TEXT NOT NULL,
               duration INTEGER NOT NULL,
               resolution TEXT NOT NULL,
               seed INTEGER,
               image_refs TEXT NOT NULL,
               audio_refs TEXT NOT NULL,
               remote_url TEXT,
               local_file TEXT,
               error TEXT,
               created_at TEXT NOT NULL,
               updated_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS generation_shot_history
               ON generations(document, shot_id, created_at DESC);
             CREATE TABLE IF NOT EXISTS generation_providers (
               task_id TEXT PRIMARY KEY, profile_id TEXT NOT NULL, base_url TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS batch_jobs (
               job_id TEXT PRIMARY KEY,
               job_type TEXT NOT NULL,
               name TEXT NOT NULL,
               document TEXT NOT NULL,
               status TEXT NOT NULL,
               scheduled_at TEXT NOT NULL,
               created_at TEXT NOT NULL,
               updated_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS batch_jobs_updated
               ON batch_jobs(updated_at DESC);
             CREATE TABLE IF NOT EXISTS batch_job_items (
               item_id TEXT PRIMARY KEY,
               job_id TEXT NOT NULL,
               shot_id TEXT NOT NULL,
               shot_title TEXT NOT NULL,
               status TEXT NOT NULL,
               prompt TEXT NOT NULL,
               duration INTEGER NOT NULL,
               resolution TEXT NOT NULL,
               seed INTEGER,
               image_refs TEXT NOT NULL,
               audio_refs TEXT NOT NULL,
               generation_task_id TEXT,
               submitted_at TEXT,
               local_file TEXT,
               error TEXT,
               applied_at TEXT,
               sort_order INTEGER NOT NULL,
               created_at TEXT NOT NULL,
               updated_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS batch_job_items_job
               ON batch_job_items(job_id, sort_order);",
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    let _ = connection.execute("ALTER TABLE batch_jobs ADD COLUMN result_file TEXT", []);
    let _ = connection.execute(
        "ALTER TABLE batch_job_items ADD COLUMN submitted_at TEXT",
        [],
    );
    let _ = connection.execute("ALTER TABLE batch_job_items ADD COLUMN profile_id TEXT", []);
    let _ = connection.execute("ALTER TABLE batch_job_items ADD COLUMN submit_url TEXT", []);
    let _ = connection.execute("ALTER TABLE batch_job_items ADD COLUMN task_mode TEXT", []);
    let has_applied_at = connection
        .prepare("PRAGMA table_info(batch_job_items)")
        .and_then(|mut statement| {
            statement
                .query_map([], |row| row.get::<_, String>(1))?
                .collect::<std::result::Result<Vec<_>, _>>()
        })
        .map_err(|e| AppError::new("database", e.to_string()))?
        .iter()
        .any(|column| column == "applied_at");
    if !has_applied_at {
        connection
            .execute_batch(
                "BEGIN;
                   ALTER TABLE batch_job_items ADD COLUMN applied_at TEXT;
                   UPDATE batch_job_items
                      SET applied_at = updated_at
                    WHERE status = 'completed'
                      AND job_id IN (
                        SELECT job_id FROM batch_jobs WHERE job_type = 'generation'
                      );
                   COMMIT;",
            )
            .map_err(|e| AppError::new("database", e.to_string()))?;
    }
    let _ = connection.execute(
        "ALTER TABLE generations ADD COLUMN image_refs TEXT NOT NULL DEFAULT '[]'",
        [],
    );
    let _ = connection.execute(
        "ALTER TABLE generations ADD COLUMN audio_refs TEXT NOT NULL DEFAULT '[]'",
        [],
    );
    let _ = connection.execute(
        "ALTER TABLE generation_providers ADD COLUMN provider_id TEXT",
        [],
    );
    let _ = connection.execute(
        "ALTER TABLE generation_providers ADD COLUMN platform TEXT",
        [],
    );
    let _ = connection.execute("ALTER TABLE generation_providers ADD COLUMN model TEXT", []);
    let _ = connection.execute(
        "ALTER TABLE generation_providers ADD COLUMN remote_context TEXT",
        [],
    );
    let _ = connection.execute("ALTER TABLE generations ADD COLUMN tier TEXT", []);
    Ok(connection)
}

fn database(root: &Path) -> Result<Connection> {
    open_database(root)
}

fn row(row: &rusqlite::Row<'_>) -> rusqlite::Result<GenerationRecord> {
    Ok(GenerationRecord {
        task_id: row.get(0)?,
        document: row.get(1)?,
        shot_id: row.get(2)?,
        status: row.get(3)?,
        prompt: row.get(4)?,
        duration: row.get(5)?,
        resolution: row.get(6)?,
        seed: row.get(7)?,
        image_refs: serde_json::from_str(&row.get::<_, String>(8)?).unwrap_or_default(),
        audio_refs: serde_json::from_str(&row.get::<_, String>(9)?).unwrap_or_default(),
        remote_url: row.get(10)?,
        local_file: row.get(11)?,
        error: row.get(12)?,
        created_at: row.get(13)?,
        updated_at: row.get(14)?,
        provider: read_binding(row, 15)?,
        tier: row.get(17)?,
        platform: row.get(18)?,
        model: row.get(19)?,
    })
}

const RECORD_SELECT: &str =
    "SELECT g.task_id, g.document, g.shot_id, g.status, g.prompt, g.duration, g.resolution,
            g.seed, g.image_refs, g.audio_refs, g.remote_url, g.local_file, g.error,
            g.created_at, g.updated_at, p.profile_id, p.base_url, g.tier, p.platform, p.model
       FROM generations AS g LEFT JOIN generation_providers AS p ON g.task_id = p.task_id";

pub fn task_provider_full(
    root: &Path,
    task_id: &str,
) -> Result<Option<(String, String, Option<String>)>> {
    use rusqlite::OptionalExtension;
    database(root)?
        .query_row(
            "SELECT profile_id, base_url, provider_id FROM generation_providers WHERE task_id = ?1",
            [task_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(|e| AppError::new("database", e.to_string()))
}

pub fn is_terminal_status(status: &str) -> bool {
    matches!(
        status.to_ascii_lowercase().as_str(),
        "completed"
            | "success"
            | "succeeded"
            | "failed"
            | "error"
            | "cancelled"
            | "canceled"
            | "unknown"
            | "download_failed"
    )
}

pub fn get_record(root: &Path, task_id: &str) -> Result<GenerationRecord> {
    get(root, task_id)
}

pub fn list_by_document(root: &Path, document: &str) -> Result<Vec<GenerationRecord>> {
    if !root.join(".drama-craft").join(DATABASE_NAME).exists() {
        return Ok(Vec::new());
    }
    let connection = database(root)?;
    let mut statement = connection
        .prepare(&format!(
            "{RECORD_SELECT} WHERE g.document = ?1 ORDER BY g.created_at DESC"
        ))
        .map_err(|e| AppError::new("database", e.to_string()))?;
    let records = statement
        .query_map(params![document], row)
        .map_err(|e| AppError::new("database", e.to_string()))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| AppError::new("database", e.to_string()))?;
    Ok(records)
}

pub fn list_all(root: &Path, limit: usize) -> Result<Vec<GenerationRecord>> {
    if !root.join(".drama-craft").join(DATABASE_NAME).exists() {
        return Ok(Vec::new());
    }
    let connection = database(root)?;
    let mut statement = connection
        .prepare(&format!(
            "{RECORD_SELECT} ORDER BY g.created_at DESC LIMIT ?1"
        ))
        .map_err(|e| AppError::new("database", e.to_string()))?;
    let records = statement
        .query_map(params![limit.clamp(1, 1000) as i64], row)
        .map_err(|e| AppError::new("database", e.to_string()))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| AppError::new("database", e.to_string()))?;
    Ok(records)
}

pub fn task_provider(root: &Path, task_id: &str) -> Result<Option<(String, String)>> {
    use rusqlite::OptionalExtension;
    database(root)?
        .query_row(
            "SELECT profile_id, base_url FROM generation_providers WHERE task_id = ?1",
            [task_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|e| AppError::new("database", e.to_string()))
}

fn task_remote_context(root: &Path, task_id: &str) -> Result<Option<Value>> {
    use rusqlite::OptionalExtension;
    let raw: Option<Option<String>> = database(root)?
        .query_row(
            "SELECT remote_context FROM generation_providers WHERE task_id = ?1",
            [task_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| AppError::new("database", e.to_string()))?;
    Ok(raw
        .flatten()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok()))
}

pub fn history(root: &Path, document: &str, shot_id: &str) -> Result<Vec<GenerationRecord>> {
    if !root.join(".drama-craft").join(DATABASE_NAME).exists() {
        return Ok(Vec::new());
    }
    let connection = database(root)?;
    let mut statement = connection
        .prepare(&format!(
            "{RECORD_SELECT} WHERE g.document = ?1 AND g.shot_id = ?2
               ORDER BY g.created_at DESC LIMIT 50"
        ))
        .map_err(|e| AppError::new("database", e.to_string()))?;
    let records = statement
        .query_map(params![document, shot_id], row)
        .map_err(|e| AppError::new("database", e.to_string()))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| AppError::new("database", e.to_string()))?;
    Ok(records)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoSource {
    task_id: String,
    local_file: String,
    resolution: String,
    provider: Option<ProviderBinding>,
}

pub fn video_sources(root: &Path, document: &str, shot_id: &str) -> Result<Vec<VideoSource>> {
    if !root.join(".drama-craft").join(DATABASE_NAME).exists() {
        return Ok(Vec::new());
    }
    let connection = database(root)?;
    let mut statement = connection
        .prepare(
            "SELECT g.task_id, g.local_file, g.resolution, p.profile_id, p.base_url
               FROM generations AS g LEFT JOIN generation_providers AS p ON g.task_id = p.task_id
              WHERE g.document = ?1 AND g.shot_id = ?2 AND g.local_file <> ''
              ORDER BY g.created_at DESC",
        )
        .map_err(|error| AppError::new("database", error.to_string()))?;
    let rows = statement
        .query_map(params![document, shot_id], |row| {
            Ok(VideoSource {
                task_id: row.get(0)?,
                local_file: row.get(1)?,
                resolution: row.get(2)?,
                provider: read_binding(row, 3)?,
            })
        })
        .map_err(|error| AppError::new("database", error.to_string()))?;
    rows.collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|error| AppError::new("database", error.to_string()))
}

fn get(root: &Path, task_id: &str) -> Result<GenerationRecord> {
    database(root)?
        .query_row(
            &format!("{RECORD_SELECT} WHERE g.task_id = ?1"),
            [task_id],
            row,
        )
        .map_err(|e| AppError::new("database", e.to_string()))
}

/// Delete a finished version and its project-local download. Markdown references
/// remain authoritative: a referenced video must be replaced before deletion.
pub fn delete(root: &Path, document: &str, shot_id: &str, task_id: &str) -> Result<()> {
    use std::path::Component;
    let doc = storage::document_path(root, document, true)?;
    let record = get(root, task_id)?;
    if record.document != document || record.shot_id != shot_id {
        return Err(AppError::new("generation", "生成记录不属于当前分镜"));
    }
    if !matches!(
        record.status.to_lowercase().as_str(),
        "completed"
            | "success"
            | "succeeded"
            | "failed"
            | "error"
            | "cancelled"
            | "canceled"
            | "unknown"
            | "download_failed"
    ) {
        return Err(AppError::new("generation", "生成中的版本不能删除"));
    }
    let mut connection = database(root)?;
    let transaction = connection
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| AppError::new("database", e.to_string()))?;
    let in_batch: bool = transaction
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM batch_job_items WHERE generation_task_id = ?1
          AND (status NOT IN ('completed', 'failed', 'cancelled')
               OR (status = 'completed' AND applied_at IS NULL)))",
            [task_id],
            |row| row.get(0),
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    if in_batch {
        return Err(AppError::new(
            "generation",
            "批量任务仍在使用此版本，请等待任务结束后再删除",
        ));
    }
    let mut video = None;
    if let Some(reference) = record.local_file.as_deref() {
        let relative = Path::new(reference);
        let parts: Vec<String> = relative
            .components()
            .filter_map(|c| match c {
                Component::Normal(v) => Some(v.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect();
        let valid_shape = relative
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
            && (parts.len() == 1 || (parts.len() == 2 && parts[0] == "制作"));
        if !valid_shape {
            return Err(AppError::new(
                "path",
                "只能删除文档旁或 制作/ 目录内的生成视频",
            ));
        }
        for part in &parts {
            storage::validate_name(part)?;
        }
        if !relative
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("mp4"))
        {
            return Err(AppError::new("media", "只能删除生成的 MP4 视频"));
        }
        let path = doc.parent().unwrap().join(relative);
        match fs::symlink_metadata(&path) {
            Ok(meta) => {
                if meta.permissions().readonly() {
                    return Err(AppError::new(
                        "media",
                        "视频为只读文件，无法删除；历史记录已保留",
                    ));
                }
                if meta.file_type().is_symlink()
                    || !meta.is_file()
                    || !fs::canonicalize(&path)?.starts_with(root)
                {
                    return Err(AppError::new("path", "不删除链接文件或项目外视频"));
                }
                video = Some(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        if crate::episodes::is_video_referenced_in_manifest(root, document, reference) {
            return Err(AppError::new(
                "media",
                "视频仍在分集 manifest.json 中被选中，请先切换版本后再删除",
            ));
        }
        let scan = storage::scan(root)?;
        if !scan.warnings.is_empty() {
            return Err(AppError::new(
                "media",
                "无法完整检查项目的视频引用，请检查项目目录权限",
            ));
        }
        for item in scan.documents {
            // Conservatively protect references, including legacy/unknown Markdown.
            let text = storage::read_document(root, &item.path)?.text;
            if text.to_lowercase().contains(&reference.to_lowercase()) {
                return Err(AppError::new(
                    "media",
                    format!("视频仍被 {} 引用，请先切换版本或移除引用", item.path),
                ));
            }
        }
        let shared: bool = transaction
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM generations WHERE task_id != ?1
              AND document = ?2 AND local_file = ?3)",
                params![task_id, document, reference],
                |row| row.get(0),
            )
            .map_err(|e| AppError::new("database", e.to_string()))?;
        if shared {
            return Err(AppError::new(
                "media",
                "其他生成版本仍在使用此视频，不能删除",
            ));
        }
    }
    transaction
        .execute(
            "DELETE FROM generation_providers WHERE task_id = ?1",
            [task_id],
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    transaction
        .execute("DELETE FROM generations WHERE task_id = ?1", [task_id])
        .map_err(|e| AppError::new("database", e.to_string()))?;
    transaction
        .execute(
            "UPDATE batch_job_items SET local_file = NULL WHERE generation_task_id = ?1",
            [task_id],
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    // Stage the file in the same directory so a failed DB commit can restore it.
    let staged = video
        .as_ref()
        .map(|path| path.with_file_name(format!(".~dc-delete-{}.mp4", uuid::Uuid::new_v4())));
    if let (Some(path), Some(staged)) = (&video, &staged) {
        fs::rename(path, staged)?;
    }
    if let Err(error) = transaction.commit() {
        if let (Some(path), Some(staged)) = (&video, &staged) {
            fs::rename(staged, path)?;
        }
        return Err(AppError::new("database", error.to_string()));
    }
    if let Some(staged) = staged {
        fs::remove_file(&staged).map_err(|e| {
            AppError::new(
                "io",
                format!(
                    "记录已删除，但视频清理失败（{}）：{e}",
                    staged.file_name().unwrap().to_string_lossy()
                ),
            )
        })?;
    }
    Ok(())
}

fn parse_http_url(raw: &str) -> Result<reqwest::Url> {
    let trimmed = raw.trim().trim_end_matches('/');
    let url = reqwest::Url::parse(trimmed)
        .map_err(|_| AppError::new("config", "请先填写有效的 http:// 或 https:// 地址"))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(AppError::new(
            "config",
            "请先填写有效的 http:// 或 https:// 地址",
        ));
    }
    Ok(url)
}

fn submit_endpoint(settings: &GenerationSettings) -> Result<String> {
    let url = parse_http_url(&settings.submit_url)?;
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

fn result_endpoint(settings: &GenerationSettings, task_id: &str) -> Result<String> {
    let template = settings.query_url.trim();
    if template.is_empty() {
        return Err(AppError::new("config", "请先填写查询任务地址"));
    }
    if template.contains("{task_id}") {
        let filled = template.replace("{task_id}", task_id);
        parse_http_url(&filled)?;
        return Ok(filled);
    }
    let base = parse_http_url(template)?;
    Ok(format!(
        "{}/{}",
        base.as_str().trim_end_matches('/'),
        task_id
    ))
}

fn formatted_authorization(settings: &GenerationSettings) -> String {
    let trimmed = settings.authorization.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if settings.is_qianwen() || settings.is_xiaoyunque() {
        crate::xiaoyunque::format_bearer(trimmed)
    } else {
        trimmed.to_owned()
    }
}

fn client(settings: &GenerationSettings) -> Result<Client> {
    let mut headers = header::HeaderMap::new();
    let auth = formatted_authorization(settings);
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
        .build()
        .map_err(|e| AppError::new("network", e.to_string()))
}

fn download_client(settings: &GenerationSettings) -> Result<Client> {
    if settings.is_qianwen() || settings.is_xiaoyunque() {
        // Pre-signed OSS / CDN download URLs reject forwarded Bearer Authorization headers.
        Client::builder()
            .no_proxy()
            .build()
            .map_err(|e| AppError::new("network", e.to_string()))
    } else {
        client(settings)
    }
}

pub fn is_qianwen_wan30(model: &str) -> bool {
    model.trim().to_ascii_lowercase().starts_with("wan3.0")
}

const QIANWEN_MAX_IMAGE_BYTES: usize = 30 * 1024 * 1024;
const QIANWEN_WAN30_MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
const QIANWEN_MAX_AUDIO_BYTES: usize = 15 * 1024 * 1024;

fn qianwen_media_mime(path: &Path, is_audio: bool, reference: &str) -> Result<&'static str> {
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
                format!("千问参考音频仅支持 WAV 或 MP3 格式：{reference}"),
            )),
        }
    } else {
        match ext.as_str() {
            "jpg" | "jpeg" => Ok("image/jpeg"),
            "png" => Ok("image/png"),
            "bmp" => Ok("image/bmp"),
            "webp" => Ok("image/webp"),
            "gif" => Ok("image/gif"),
            _ => Err(AppError::new(
                "media",
                format!("千问参考图片不支持该格式：{reference}"),
            )),
        }
    }
}

fn qianwen_media(
    root: &Path,
    document: &str,
    reference: &str,
    is_audio: bool,
    max_image_bytes: usize,
) -> Result<String> {
    if reference.starts_with("https://")
        || reference.starts_with("http://")
        || reference.starts_with("oss://")
    {
        return Ok(reference.to_owned());
    }
    let media = storage::resolve_media(root, document, reference)?;
    let path = media
        .path
        .ok_or_else(|| AppError::new("media", format!("参考素材不存在：{reference}")))?;
    let path = Path::new(&path);
    let media_mime = qianwen_media_mime(path, is_audio, reference)?;
    let bytes = fs::read(path)?;
    let limit = if is_audio {
        QIANWEN_MAX_AUDIO_BYTES
    } else {
        max_image_bytes
    };
    if bytes.len() > limit {
        let limit_mb = limit / (1024 * 1024);
        return Err(AppError::new(
            "media",
            format!("参考素材超过千问 {limit_mb} MB 大小限制：{reference}"),
        ));
    }
    Ok(format!(
        "data:{media_mime};base64,{}",
        STANDARD.encode(bytes)
    ))
}

fn mime(path: &Path) -> Result<&'static str> {
    match path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "jpg" | "jpeg" => Ok("image/jpeg"),
        "png" => Ok("image/png"),
        "webp" => Ok("image/webp"),
        "mp3" => Ok("audio/mpeg"),
        "wav" => Ok("audio/wav"),
        "flac" => Ok("audio/flac"),
        "mp4" => Ok("video/mp4"),
        _ => Err(AppError::new("media", "参考素材格式不受视频接口支持")),
    }
}

fn api_media(root: &Path, document: &str, reference: &str) -> Result<String> {
    if reference.starts_with("https://") || reference.starts_with("http://") {
        return Ok(reference.to_owned());
    }
    let media = storage::resolve_media(root, document, reference)?;
    let path = media
        .path
        .ok_or_else(|| AppError::new("media", format!("参考素材不存在：{reference}")))?;
    let path = Path::new(&path);
    Ok(format!(
        "data:{};base64,{}",
        mime(path)?,
        STANDARD.encode(fs::read(path)?)
    ))
}

async fn envelope(response: reqwest::Response) -> Result<Value> {
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|e| AppError::new("network", e.to_string()))?;
    if !status.is_success() {
        return Err(AppError::new("api", format!("API 返回 {status}：{text}")));
    }
    let value: Value = serde_json::from_str(&text)
        .map_err(|_| AppError::new("api", format!("API 返回内容不是 JSON：{text}")))?;
    let code = value
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !code.is_empty() && !code.eq_ignore_ascii_case("success") {
        let message = value.get("msg").and_then(Value::as_str).unwrap_or(code);
        return Err(AppError::new("api", message));
    }
    Ok(value)
}

async fn qianwen_envelope(response: reqwest::Response) -> Result<Value> {
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|e| AppError::new("network", e.to_string()))?;
    let parsed = serde_json::from_str::<Value>(&text).ok();
    if !status.is_success() {
        if let Some(value) = parsed {
            let code = value
                .get("code")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let message = value
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if !code.is_empty() || !message.is_empty() {
                let detail = match (code.is_empty(), message.is_empty()) {
                    (false, false) => format!("{code}：{message}"),
                    (false, true) => code.to_owned(),
                    (true, false) => message.to_owned(),
                    (true, true) => text.clone(),
                };
                return Err(AppError::new(
                    "api",
                    format!("千问 API 返回 {status}：{detail}"),
                ));
            }
        }
        return Err(AppError::new(
            "api",
            format!("千问 API 返回 {status}：{text}"),
        ));
    }
    let value =
        parsed.ok_or_else(|| AppError::new("api", format!("API 返回内容不是 JSON：{text}")))?;
    let code = value
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !code.is_empty() {
        let message = value.get("message").and_then(Value::as_str).unwrap_or(code);
        return Err(AppError::new("api", format!("{code}：{message}")));
    }
    Ok(value)
}

fn qianwen_output_error(output: &Value, default_message: &str) -> String {
    let code = output
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let message = output
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    match (code.is_empty(), message.is_empty()) {
        (false, false) => format!("{code}：{message}"),
        (false, true) => code.to_owned(),
        (true, false) => message.to_owned(),
        (true, true) => default_message.to_owned(),
    }
}

fn normalize_qianwen_status(raw: &str) -> &'static str {
    match raw.trim().to_ascii_uppercase().as_str() {
        "PENDING" => "pending",
        "RUNNING" => "running",
        "SUCCEEDED" => "completed",
        "FAILED" => "failed",
        "CANCELED" | "CANCELLED" => "cancelled",
        "UNKNOWN" => "unknown",
        _ => "running",
    }
}

fn resolution_prefix_match(shot: &str, item: &str) -> bool {
    let shot_lower = shot.to_ascii_lowercase();
    let item_lower = item.to_ascii_lowercase();
    match item_lower.strip_prefix(&shot_lower) {
        Some(rest) => {
            rest.is_empty()
                || rest.starts_with('(')
                || rest.starts_with(' ')
                || rest.starts_with('（')
        }
        None => false,
    }
}

pub(crate) fn resolve_resolution(value: &str, resolutions: &[String]) -> Result<String> {
    if resolutions.is_empty() {
        return Err(AppError::new(
            "config",
            "当前 API 配置未设置 resolution 列表",
        ));
    }
    let shot = value.trim();
    if shot.is_empty() {
        return Ok(resolutions[0].clone());
    }
    if let Some(exact) = resolutions.iter().find(|item| item.as_str() == shot) {
        return Ok(exact.clone());
    }
    if let Some(exact_ci) = resolutions
        .iter()
        .find(|item| item.eq_ignore_ascii_case(shot))
    {
        return Ok(exact_ci.clone());
    }
    let prefixed: Vec<&String> = resolutions
        .iter()
        .filter(|item| resolution_prefix_match(shot, item))
        .collect();
    if prefixed.len() == 1 {
        return Ok(prefixed[0].clone());
    }
    if prefixed.len() > 1 {
        return Ok(prefixed
            .iter()
            .find(|item| item.contains('('))
            .copied()
            .unwrap_or(prefixed[0])
            .clone());
    }
    if let Ok(target) = crate::settings::parse_happywan_resolution(shot) {
        if let Some(matched) = resolutions.iter().find(|item| {
            crate::settings::parse_happywan_resolution(item)
                .map(|parsed| parsed == target)
                .unwrap_or(false)
        }) {
            return Ok(matched.clone());
        }
    }
    Err(AppError::new(
        "input",
        "视频分辨率不在当前 API 配置的 resolution 列表中",
    ))
}

pub async fn submit(
    root: &Path,
    settings: &GenerationSettings,
    input: GenerationInput,
) -> Result<GenerationRecord> {
    submit_with_tier(root, settings, input, "manual").await
}

pub async fn submit_with_tier(
    root: &Path,
    settings: &GenerationSettings,
    input: GenerationInput,
    tier: &str,
) -> Result<GenerationRecord> {
    let normalized_tier = match tier.trim().to_ascii_lowercase().as_str() {
        "draft" => "draft",
        "final" => "final",
        _ => "manual",
    };
    let record = submit_inner(root, settings, input).await?;
    database(root)?
        .execute(
            "UPDATE generations SET tier = ?2 WHERE task_id = ?1",
            params![record.task_id, normalized_tier],
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    get(root, &record.task_id)
}

async fn submit_inner(
    root: &Path,
    settings: &GenerationSettings,
    input: GenerationInput,
) -> Result<GenerationRecord> {
    if settings.is_xiaoyunque() {
        return submit_xiaoyunque(root, settings, input).await;
    }
    if settings.is_qianwen() {
        return submit_qianwen(root, settings, input).await;
    }
    if input.prompt.trim().is_empty() || input.prompt.chars().count() > 20_000 {
        return Err(AppError::new("input", "视频提示词须为 1—20000 个字符"));
    }
    if !(1..=15).contains(&input.duration) {
        return Err(AppError::new("input", "视频时长须为 1—15 秒"));
    }
    let resolution = resolve_resolution(&input.resolution, &settings.resolutions)?;
    if input.image_refs.is_empty() || input.image_refs.len() > 9 || input.audio_refs.len() > 3 {
        return Err(AppError::new(
            "input",
            "需要 1—9 张参考图，最多可带 3 个参考音频",
        ));
    }
    let mut body = json!({
        "prompt": input.prompt,
        "duration": input.duration,
        "resolution": resolution,
    });
    if let Some(seed) = input.seed {
        body["seed"] = json!(seed);
    }
    for (index, reference) in input.image_refs.iter().enumerate() {
        body[format!("ref_image_{index}")] = json!(api_media(root, &input.document, reference)?);
    }
    for (index, reference) in input.audio_refs.iter().enumerate() {
        body[format!("ref_audio_{index}")] = json!(api_media(root, &input.document, reference)?);
    }
    let value = envelope(
        client(settings)?
            .post(submit_endpoint(settings)?)
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::new("network", e.to_string()))?,
    )
    .await?;
    let data = value.get("data").unwrap_or(&value);
    let task_id = data
        .get("task_id")
        .or_else(|| data.get("taskId"))
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| AppError::new("api", "提交成功，但返回内容缺少 task_id"))?
        .to_owned();
    let status = data
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("submitted")
        .to_owned();
    let remote_url = result_url(data);
    persist_submitted_record(
        root,
        settings,
        &input,
        &task_id,
        &status,
        &resolution,
        input.seed,
        remote_url,
        None,
        None,
    )
    .await
}

async fn submit_qianwen(
    root: &Path,
    settings: &GenerationSettings,
    input: GenerationInput,
) -> Result<GenerationRecord> {
    let model = settings.model.trim();
    if model.is_empty() {
        return Err(AppError::new(
            "config",
            "请先在视频 API 设置中填写千问模型名称（如 happywan 或 wan3.0-video）",
        ));
    }
    if input.prompt.trim().is_empty() || input.prompt.chars().count() > 25_000 {
        return Err(AppError::new("input", "视频提示词须为 1—25000 个字符"));
    }
    let wan30 = is_qianwen_wan30(model);
    let max_duration = if wan30 { 30 } else { 45 };
    let max_images = if wan30 { 10 } else { 50 };
    let max_audios = if wan30 { 5 } else { 10 };
    let max_image_bytes = if wan30 {
        QIANWEN_WAN30_MAX_IMAGE_BYTES
    } else {
        QIANWEN_MAX_IMAGE_BYTES
    };
    if input.duration != -1 && !(2..=max_duration).contains(&input.duration) {
        return Err(AppError::new(
            "input",
            format!("千问 {model} 视频时长须为 -1（智能时长）或 2—{max_duration} 秒"),
        ));
    }
    let resolution = resolve_resolution(&input.resolution, &settings.resolutions)?;
    let (hw_resolution, hw_ratio) = crate::settings::parse_happywan_resolution(&resolution)?;
    if input.image_refs.len() > max_images || input.audio_refs.len() > max_audios {
        return Err(AppError::new(
            "input",
            format!("千问 {model} 最多支持 {max_images} 张参考图、{max_audios} 段参考音频"),
        ));
    }
    let use_first_frame = input
        .task_mode
        .as_deref()
        .is_some_and(|mode| mode.eq_ignore_ascii_case("first_frame"));
    if use_first_frame
        && (!(1..=2).contains(&input.image_refs.len()) || !input.audio_refs.is_empty())
    {
        return Err(AppError::new(
            "input",
            "首帧/首尾帧模式（first_frame）支持 1—2 张图像，且不能与多图或音频参考混用",
        ));
    }
    let mut media = Vec::new();
    let mut has_oss_url = false;
    if use_first_frame {
        let first_url = qianwen_media(
            root,
            &input.document,
            &input.image_refs[0],
            false,
            max_image_bytes,
        )?;
        has_oss_url |= first_url.starts_with("oss://");
        media.push(json!({ "type": "first_frame", "url": first_url }));
        if let Some(last_ref) = input.image_refs.get(1) {
            let last_url = qianwen_media(root, &input.document, last_ref, false, max_image_bytes)?;
            has_oss_url |= last_url.starts_with("oss://");
            media.push(json!({ "type": "last_frame", "url": last_url }));
        }
    } else {
        for reference in &input.image_refs {
            let url = qianwen_media(root, &input.document, reference, false, max_image_bytes)?;
            has_oss_url |= url.starts_with("oss://");
            media.push(json!({ "type": "reference_image", "url": url }));
        }
        for reference in &input.audio_refs {
            let url = qianwen_media(root, &input.document, reference, true, max_image_bytes)?;
            has_oss_url |= url.starts_with("oss://");
            media.push(json!({ "type": "reference_audio", "url": url }));
        }
    }
    let mut input_obj = json!({ "prompt": input.prompt });
    if !media.is_empty() {
        input_obj["media"] = Value::Array(media.clone());
    }
    let mut parameters = json!({
        "resolution": hw_resolution,
        "ratio": hw_ratio,
        "duration": input.duration,
        "audio": settings.audio,
        "watermark": settings.watermark,
    });
    if wan30 {
        parameters["prompt_extend"] = json!(settings.prompt_extend);
    } else {
        let reference_task_type = if use_first_frame || media.is_empty() {
            "auto"
        } else {
            "reference"
        };
        parameters["reference_task_type"] = json!(reference_task_type);
    }
    let body = json!({
        "model": model,
        "input": input_obj,
        "parameters": parameters,
    });
    let mut request = client(settings)?
        .post(submit_endpoint(settings)?)
        .header("X-DashScope-Async", "enable")
        .json(&body);
    if has_oss_url {
        request = request.header("X-DashScope-OssResourceResolve", "enable");
    }
    let value = qianwen_envelope(
        request
            .send()
            .await
            .map_err(|e| AppError::new("network", e.to_string()))?,
    )
    .await?;
    let output = value
        .get("output")
        .ok_or_else(|| AppError::new("api", "千问 API 返回内容缺少 output"))?;
    let task_id = output
        .get("task_id")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| AppError::new("api", "提交成功，但返回内容缺少 output.task_id"))?
        .to_owned();
    let raw_status = output
        .get("task_status")
        .and_then(Value::as_str)
        .unwrap_or("PENDING");
    let normalized = normalize_qianwen_status(raw_status);
    let (status, error) = match normalized {
        "failed" => ("failed", Some(qianwen_output_error(output, "视频生成失败"))),
        "unknown" => ("failed", Some("任务不存在或状态未知（UNKNOWN）".to_owned())),
        "cancelled" => (
            "cancelled",
            Some(qianwen_output_error(output, "任务已取消")),
        ),
        other => (other, None),
    };
    let remote_url = output
        .get("video_url")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    persist_submitted_record(
        root,
        settings,
        &input,
        &task_id,
        status,
        &resolution,
        None,
        remote_url,
        error,
        None,
    )
    .await
}

async fn submit_xiaoyunque(
    root: &Path,
    settings: &GenerationSettings,
    input: GenerationInput,
) -> Result<GenerationRecord> {
    let resolution = resolve_resolution(&input.resolution, &settings.resolutions)?;
    let (xyq_resolution, xyq_ratio, use_first_frame) = crate::xiaoyunque::validate_input(
        &settings.model,
        &input.prompt,
        input.duration,
        &resolution,
        &input.image_refs,
        &input.audio_refs,
        input.task_mode.as_deref(),
    )?;
    if settings.authorization.trim().is_empty() {
        return Err(AppError::new(
            "config",
            "请先在平台账号中填写小云雀 Access Key",
        ));
    }
    let submit_url = submit_endpoint(settings)?;
    let upload_url = parse_http_url(&settings.upload_url)?
        .as_str()
        .trim_end_matches('/')
        .to_owned();
    let http = client(settings)?;

    let mut image_ids = Vec::with_capacity(input.image_refs.len());
    let mut audio_ids = Vec::with_capacity(input.audio_refs.len());
    let mut cache_keys = Vec::with_capacity(input.image_refs.len() + input.audio_refs.len());
    for reference in &input.image_refs {
        let (asset_id, cache_key) = crate::xiaoyunque::upload_media(
            &http,
            &upload_url,
            &settings.provider_id,
            root,
            &input.document,
            reference,
            false,
        )
        .await?;
        image_ids.push(asset_id);
        cache_keys.push(cache_key);
    }
    for reference in &input.audio_refs {
        let (asset_id, cache_key) = crate::xiaoyunque::upload_media(
            &http,
            &upload_url,
            &settings.provider_id,
            root,
            &input.document,
            reference,
            true,
        )
        .await?;
        audio_ids.push(asset_id);
        cache_keys.push(cache_key);
    }

    let submitted = match crate::xiaoyunque::submit_run(
        &http,
        &submit_url,
        &settings.model,
        &input.prompt,
        input.duration,
        xyq_resolution,
        xyq_ratio,
        use_first_frame,
        &image_ids,
        &audio_ids,
    )
    .await
    {
        Ok(res) => res,
        Err(err) => {
            if err.message.contains("资产") {
                crate::xiaoyunque::evict_cached_assets(&cache_keys);
            }
            return Err(err);
        }
    };

    let context = json!({
        "threadId": submitted.thread_id,
        "runId": submitted.run_id,
        "webThreadLink": submitted.web_thread_link,
    });
    persist_submitted_record(
        root,
        settings,
        &input,
        &submitted.run_id,
        submitted.status,
        &resolution,
        None,
        None,
        None,
        Some(&context),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn persist_submitted_record(
    root: &Path,
    settings: &GenerationSettings,
    input: &GenerationInput,
    task_id: &str,
    status: &str,
    resolution: &str,
    seed: Option<i64>,
    remote_url: Option<String>,
    error: Option<String>,
    remote_context: Option<&Value>,
) -> Result<GenerationRecord> {
    let now = Local::now().to_rfc3339_opts(SecondsFormat::Secs, false);
    let context_json = remote_context.map(|v| serde_json::to_string(v).unwrap_or_default());
    {
        let mut connection = database(root)?;
        let transaction = connection
            .transaction()
            .map_err(|e| AppError::new("database", e.to_string()))?;
        transaction
            .execute(
                "INSERT OR REPLACE INTO generations
             (task_id, document, shot_id, status, prompt, duration, resolution, seed,
              image_refs, audio_refs, remote_url, error, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)",
                params![
                    task_id,
                    input.document,
                    input.shot_id,
                    status,
                    input.prompt,
                    input.duration,
                    resolution,
                    seed,
                    serde_json::to_string(&input.image_refs).unwrap_or_default(),
                    serde_json::to_string(&input.audio_refs).unwrap_or_default(),
                    remote_url,
                    error,
                    now,
                ],
            )
            .map_err(|e| AppError::new("database", e.to_string()))?;
        transaction
            .execute(
                "INSERT OR REPLACE INTO generation_providers
                 (task_id, profile_id, base_url, provider_id, platform, model, remote_context)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    task_id,
                    settings.profile_id,
                    settings.submit_url,
                    settings.provider_id,
                    settings.platform_type,
                    settings.model,
                    context_json,
                ],
            )
            .map_err(|e| AppError::new("database", e.to_string()))?;
        transaction
            .commit()
            .map_err(|e| AppError::new("database", e.to_string()))?;
    }
    let record = get(root, task_id)?;
    if matches!(
        status.to_ascii_lowercase().as_str(),
        "completed" | "success" | "succeeded"
    ) {
        if let Some(url) = record.remote_url.clone() {
            let (stored_status, local_file, download_error) =
                match download(root, settings, &record, &url).await {
                    Ok(file) => (status.to_owned(), Some(file), None),
                    Err(e) => ("download_failed".into(), None, Some(e.message)),
                };
            database(root)?
                .execute(
                    "UPDATE generations SET status = ?2, local_file = ?3, error = ?4,
                            updated_at = ?5 WHERE task_id = ?1",
                    params![
                        task_id,
                        stored_status,
                        local_file,
                        download_error,
                        Local::now().to_rfc3339_opts(SecondsFormat::Secs, false),
                    ],
                )
                .map_err(|e| AppError::new("database", e.to_string()))?;
        }
    }
    get(root, task_id)
}

fn result_url(data: &Value) -> Option<String> {
    data.get("results")?
        .as_array()?
        .iter()
        .find(|item| {
            item.get("type").and_then(Value::as_str) == Some("video")
                || item.get("file_type").and_then(Value::as_str) == Some("mp4")
        })?
        .get("url")?
        .as_str()
        .map(ToOwned::to_owned)
}

fn video_stem(document: &Path, shot_id: &str, timestamp: &str) -> String {
    if let Some(number) = crate::naming::episode_number(document) {
        format!("{number} {shot_id}_{timestamp}")
    } else {
        format!("{shot_id}_{timestamp}")
    }
}

fn same_file_contents(left: &Path, right: &Path) -> std::io::Result<bool> {
    if fs::metadata(left)?.len() != fs::metadata(right)?.len() {
        return Ok(false);
    }
    let mut left = fs::File::open(left)?;
    let mut right = fs::File::open(right)?;
    let mut left_buffer = [0_u8; 64 * 1024];
    let mut right_buffer = [0_u8; 64 * 1024];
    loop {
        let left_count = left.read(&mut left_buffer)?;
        let right_count = right.read(&mut right_buffer)?;
        if left_count != right_count || left_buffer[..left_count] != right_buffer[..right_count] {
            return Ok(false);
        }
        if left_count == 0 {
            return Ok(true);
        }
    }
}

fn persist_download(
    mut temp: tempfile::NamedTempFile,
    parent: &Path,
    stem: &str,
    task_id: &str,
) -> Result<String> {
    let task_suffix = &task_id[..8.min(task_id.len())];
    for collision in 0_u32.. {
        let filename = match collision {
            0 => format!("{stem}.mp4"),
            1 => format!("{stem}_{task_suffix}.mp4"),
            number => format!("{stem}_{task_suffix}_{number}.mp4"),
        };
        let target = parent.join(&filename);
        match temp.persist_noclobber(&target) {
            Ok(_) => return Ok(filename),
            Err(error) if target.is_file() => {
                temp = error.file;
                if same_file_contents(temp.path(), &target)? {
                    return Ok(filename);
                }
            }
            Err(error) => return Err(AppError::from(error.error)),
        }
    }
    unreachable!()
}

async fn download(
    root: &Path,
    settings: &GenerationSettings,
    record: &GenerationRecord,
    url: &str,
) -> Result<String> {
    let document = storage::document_path(root, &record.document, true)?;
    let doc_parent = document
        .parent()
        .ok_or_else(|| AppError::new("path", "文档缺少父目录"))?;
    let in_episode = crate::episodes::episode_selector_from_document(&record.document).is_some();
    let target_dir = if in_episode {
        let dir = doc_parent.join("制作");
        fs::create_dir_all(&dir)?;
        dir
    } else {
        doc_parent.to_path_buf()
    };
    let timestamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
    let stem = video_stem(&document, &record.shot_id, &timestamp);
    let mut response = download_client(settings)?
        .get(url)
        .send()
        .await
        .map_err(|e| AppError::new("network", e.to_string()))?;
    if !response.status().is_success() {
        return Err(AppError::new(
            "download",
            format!("视频下载失败：{}", response.status()),
        ));
    }
    let mut temp = tempfile::NamedTempFile::new_in(&target_dir)?;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| AppError::new("download", e.to_string()))?
    {
        temp.write_all(&chunk)?;
    }
    temp.as_file().sync_all()?;
    let filename = persist_download(temp, &target_dir, &stem, &record.task_id)?;
    if in_episode {
        Ok(format!("制作/{filename}"))
    } else {
        Ok(filename)
    }
}

pub async fn poll(
    root: &Path,
    settings: &GenerationSettings,
    task_id: &str,
) -> Result<GenerationRecord> {
    let existing = get(root, task_id)?;
    if existing.status == "completed" && existing.local_file.is_some() {
        return Ok(existing);
    }
    if settings.is_xiaoyunque() {
        return poll_xiaoyunque(root, settings, task_id, &existing).await;
    }
    if settings.is_qianwen() {
        return poll_qianwen(root, settings, task_id, &existing).await;
    }
    let value = envelope(
        client(settings)?
            .get(result_endpoint(settings, task_id)?)
            .send()
            .await
            .map_err(|e| AppError::new("network", e.to_string()))?,
    )
    .await?;
    let data = value.get("data").unwrap_or(&value);
    let status = data
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("processing");
    let failed = matches!(
        status.to_ascii_lowercase().as_str(),
        "failed" | "error" | "cancelled" | "canceled"
    );
    let remote_url = result_url(data);
    let mut local_file = existing.local_file.clone();
    let mut error = if failed {
        Some(
            value
                .get("msg")
                .and_then(Value::as_str)
                .unwrap_or("视频生成失败")
                .to_owned(),
        )
    } else {
        None
    };
    let completed = matches!(
        status.to_ascii_lowercase().as_str(),
        "completed" | "success" | "succeeded"
    );
    if completed && local_file.is_none() {
        match remote_url.as_deref() {
            Some(url) => match download(root, settings, &existing, url).await {
                Ok(file) => local_file = Some(file),
                Err(e) => error = Some(e.message),
            },
            None => error = Some("任务已完成，但结果中没有视频地址".into()),
        }
    }
    let stored_status = if completed && local_file.is_none() {
        "download_failed"
    } else {
        status
    };
    database(root)?
        .execute(
            "UPDATE generations SET status = ?2, remote_url = ?3, local_file = ?4,
                    error = ?5, updated_at = ?6 WHERE task_id = ?1",
            params![
                task_id,
                stored_status,
                remote_url,
                local_file,
                error,
                Local::now().to_rfc3339_opts(SecondsFormat::Secs, false),
            ],
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    get(root, task_id)
}

async fn poll_xiaoyunque(
    root: &Path,
    settings: &GenerationSettings,
    task_id: &str,
    existing: &GenerationRecord,
) -> Result<GenerationRecord> {
    let context = task_remote_context(root, task_id)?.ok_or_else(|| {
        AppError::new("api", "缺少小云雀任务会话上下文（thread_id），无法查询结果")
    })?;
    let thread_id = context
        .get("threadId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::new("api", "缺少小云雀 thread_id，无法查询结果"))?;
    let run_id = context
        .get("runId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(task_id);
    let query_url = parse_http_url(&settings.query_url)?
        .as_str()
        .trim_end_matches('/')
        .to_owned();
    let polled =
        crate::xiaoyunque::query_result(&client(settings)?, &query_url, thread_id, run_id).await?;

    let mut local_file = existing.local_file.clone();
    let mut error = polled.error;
    if polled.status == "completed" && local_file.is_none() {
        match polled.remote_url.as_deref() {
            Some(url) => match download(root, settings, existing, url).await {
                Ok(file) => local_file = Some(file),
                Err(e) => error = Some(e.message),
            },
            None => error = Some("任务已完成，但小云雀返回中没有 video_urls".into()),
        }
    }
    let stored_status = if polled.status == "completed" && local_file.is_none() {
        "download_failed"
    } else {
        polled.status
    };
    database(root)?
        .execute(
            "UPDATE generations SET status = ?2, remote_url = ?3, local_file = ?4,
                    error = ?5, updated_at = ?6 WHERE task_id = ?1",
            params![
                task_id,
                stored_status,
                polled.remote_url,
                local_file,
                error,
                Local::now().to_rfc3339_opts(SecondsFormat::Secs, false),
            ],
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    get(root, task_id)
}

async fn poll_qianwen(
    root: &Path,
    settings: &GenerationSettings,
    task_id: &str,
    existing: &GenerationRecord,
) -> Result<GenerationRecord> {
    let value = qianwen_envelope(
        client(settings)?
            .get(result_endpoint(settings, task_id)?)
            .send()
            .await
            .map_err(|e| AppError::new("network", e.to_string()))?,
    )
    .await?;
    let output = value
        .get("output")
        .ok_or_else(|| AppError::new("api", "千问查询返回缺少 output"))?;
    let raw_status = output
        .get("task_status")
        .and_then(Value::as_str)
        .unwrap_or("RUNNING");
    let normalized = normalize_qianwen_status(raw_status);
    let remote_url = output
        .get("video_url")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned);
    let mut local_file = existing.local_file.clone();
    let mut error = match normalized {
        "failed" => Some(qianwen_output_error(output, "视频生成失败")),
        "unknown" => Some("任务不存在或已超过 24 小时查询有效期（UNKNOWN）".to_owned()),
        "cancelled" => Some(qianwen_output_error(output, "任务已取消")),
        _ => None,
    };
    if normalized == "completed" && local_file.is_none() {
        match remote_url.as_deref() {
            Some(url) => match download(root, settings, existing, url).await {
                Ok(file) => local_file = Some(file),
                Err(e) => error = Some(e.message),
            },
            None => error = Some("任务已完成，但结果中没有 video_url".into()),
        }
    }
    let stored_status = if normalized == "completed" && local_file.is_none() {
        "download_failed"
    } else if normalized == "unknown" {
        "failed"
    } else {
        normalized
    };
    database(root)?
        .execute(
            "UPDATE generations SET status = ?2, remote_url = ?3, local_file = ?4,
                    error = ?5, updated_at = ?6 WHERE task_id = ?1",
            params![
                task_id,
                stored_status,
                remote_url,
                local_file,
                error,
                Local::now().to_rfc3339_opts(SecondsFormat::Secs, false),
            ],
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    get(root, task_id)
}

pub fn import_media(
    root: &Path,
    document: &str,
    source: &str,
    shot_id: &str,
    slot: &str,
) -> Result<String> {
    let source = fs::canonicalize(source)?;
    if !source.is_file() {
        return Err(AppError::new("media", "请选择图片或音频文件"));
    }
    mime(&source)?;
    let extension = source
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("bin");
    let in_episode = crate::episodes::episode_selector_from_document(document).is_some();
    let is_audio = storage::media_kind(&source) == Some("audio");
    let sub_folder = if in_episode {
        Some(if is_audio { "配音" } else { "素材" })
    } else {
        None
    };
    let document = storage::document_path(root, document, true)?;
    let doc_parent = document
        .parent()
        .ok_or_else(|| AppError::new("path", "文档缺少父目录"))?;
    let parent = match sub_folder {
        Some(folder) => {
            let dir = doc_parent.join(folder);
            fs::create_dir_all(&dir)?;
            dir
        }
        None => doc_parent.to_path_buf(),
    };
    let safe_slot: String = slot
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let filename = format!(
        "{}_{}_{}_{}.{}",
        shot_id,
        safe_slot,
        Local::now().format("%Y%m%d-%H%M%S"),
        &suffix[..8],
        extension
    );
    let destination = parent.join(&filename);
    let bytes = fs::read(source)?;
    storage::atomic_write(&destination, &bytes, true)?;
    match sub_folder {
        Some(folder) => Ok(format!("{folder}/{filename}")),
        None => Ok(filename),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Read,
        net::{TcpListener, TcpStream},
        thread,
    };
    use tempfile::tempdir;

    fn deletion_fixture(root: &Path, status: &str, file: Option<&str>) {
        fs::write(root.join("01.md"), "# 示例剧集\n").unwrap();
        database(root).unwrap().execute(
            "INSERT INTO generations (task_id, document, shot_id, status, prompt,
                duration, resolution, image_refs, audio_refs, local_file, created_at, updated_at)
             VALUES ('delete-task', '01.md', 'S001', ?1, '示例提示词', 5, '720p', '[]', '[]', ?2, '2026-01-01', '2026-01-01')",
            params![status, file],
        ).unwrap();
        database(root).unwrap().execute(
            "INSERT INTO generation_providers (task_id, profile_id, base_url) VALUES ('delete-task', 'profile', 'https://example.test')", [],
        ).unwrap();
    }

    #[test]
    fn delete_generation_removes_video_record_and_provider() {
        let temp = tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        deletion_fixture(&root, "completed", Some("result.mp4"));
        fs::write(root.join("result.mp4"), b"video").unwrap();
        fs::write(root.join("other.mp4"), b"keep").unwrap();
        delete(&root, "01.md", "S001", "delete-task").unwrap();
        assert!(!root.join("result.mp4").exists());
        assert_eq!(fs::read(root.join("other.mp4")).unwrap(), b"keep");
        assert!(history(&root, "01.md", "S001").unwrap().is_empty());
        assert!(task_provider(&root, "delete-task").unwrap().is_none());
        assert_eq!(
            fs::read_to_string(root.join("01.md")).unwrap(),
            "# 示例剧集\n"
        );
    }

    #[test]
    fn delete_generation_accepts_missing_or_not_downloaded_video() {
        for file in [None, Some("missing.mp4")] {
            let temp = tempdir().unwrap();
            let root = fs::canonicalize(temp.path()).unwrap();
            deletion_fixture(&root, "failed", file);
            delete(&root, "01.md", "S001", "delete-task").unwrap();
            assert!(history(&root, "01.md", "S001").unwrap().is_empty());
        }
    }

    #[test]
    fn delete_generation_protects_references_in_other_documents() {
        let temp = tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        deletion_fixture(&root, "completed", Some("result.mp4"));
        fs::write(root.join("result.mp4"), b"video").unwrap();
        fs::write(
            root.join("02.md"),
            "视频文件：`RESULT.mp4`\n未知字段保持原样",
        )
        .unwrap();
        assert_eq!(
            delete(&root, "01.md", "S001", "delete-task")
                .unwrap_err()
                .code,
            "media"
        );
        assert!(root.join("result.mp4").exists());
        assert_eq!(history(&root, "01.md", "S001").unwrap().len(), 1);
    }

    #[test]
    fn delete_generation_ignores_backup_references_and_preserves_backup_documents() {
        let temp = tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        deletion_fixture(&root, "completed", Some("result.mp4"));
        fs::write(root.join("result.mp4"), b"video").unwrap();
        let backups = root.join("output/revisions/修订前");
        fs::create_dir_all(&backups).unwrap();
        let backup_text = "视频文件：`RESULT.mp4`\n历史备份保持原样";
        fs::write(backups.join("01.md"), backup_text).unwrap();
        fs::write(backups.join("未编码.md"), [0xff, 0xfe]).unwrap();

        delete(&root, "01.md", "S001", "delete-task").unwrap();

        assert!(!root.join("result.mp4").exists());
        assert!(history(&root, "01.md", "S001").unwrap().is_empty());
        assert!(task_provider(&root, "delete-task").unwrap().is_none());
        assert_eq!(
            fs::read_to_string(backups.join("01.md")).unwrap(),
            backup_text
        );
        assert_eq!(fs::read(backups.join("未编码.md")).unwrap(), [0xff, 0xfe]);
    }

    #[test]
    fn delete_generation_rejects_running_wrong_shot_and_unsafe_paths() {
        for (status, file, shot) in [
            ("running", "result.mp4", "S001"),
            ("completed", "result.mp4", "S002"),
            ("completed", "../result.mp4", "S001"),
            ("completed", "C:\\result.mp4", "S001"),
            ("completed", "folder/result.mp4", "S001"),
            ("completed", "notes.md", "S001"),
        ] {
            let temp = tempdir().unwrap();
            let root = fs::canonicalize(temp.path()).unwrap();
            deletion_fixture(&root, status, Some(file));
            fs::write(root.join("result.mp4"), b"video").unwrap();
            assert!(delete(&root, "01.md", shot, "delete-task").is_err());
            assert_eq!(fs::read(root.join("result.mp4")).unwrap(), b"video");
            assert_eq!(history(&root, "01.md", "S001").unwrap().len(), 1);
        }
    }

    #[test]
    fn delete_generation_database_failure_keeps_video_and_provider() {
        let temp = tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        deletion_fixture(&root, "completed", Some("result.mp4"));
        fs::write(root.join("result.mp4"), b"video").unwrap();
        database(&root)
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER reject_delete BEFORE DELETE ON generations
             BEGIN SELECT RAISE(ABORT, 'fixture failure'); END;",
            )
            .unwrap();
        assert!(delete(&root, "01.md", "S001", "delete-task").is_err());
        assert_eq!(fs::read(root.join("result.mp4")).unwrap(), b"video");
        assert_eq!(history(&root, "01.md", "S001").unwrap().len(), 1);
        assert!(task_provider(&root, "delete-task").unwrap().is_some());
    }

    #[test]
    fn delete_generation_protects_shared_downloads() {
        let temp = tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        deletion_fixture(&root, "completed", Some("result.mp4"));
        fs::write(root.join("result.mp4"), b"video").unwrap();
        database(&root)
            .unwrap()
            .execute_batch(
                "INSERT INTO generations SELECT 'other-task', document, shot_id, status,
             prompt, duration, resolution, seed, image_refs, audio_refs, remote_url,
             local_file, error, created_at, updated_at, tier FROM generations;",
            )
            .unwrap();
        assert!(delete(&root, "01.md", "S001", "delete-task").is_err());
        assert!(root.join("result.mp4").exists());
    }

    #[test]
    fn delete_generation_waits_for_batch_application_then_clears_batch_reference() {
        let temp = tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        deletion_fixture(&root, "completed", Some("result.mp4"));
        fs::write(root.join("result.mp4"), b"video").unwrap();
        database(&root).unwrap().execute_batch(
            "INSERT INTO batch_job_items
             (item_id, job_id, shot_id, shot_title, status, prompt, duration, resolution,
              image_refs, audio_refs, generation_task_id, local_file, sort_order, created_at, updated_at)
             VALUES ('item', 'job', 'S001', '示例', 'completed', '示例', 5, '720p',
              '[]', '[]', 'delete-task', 'result.mp4', 0, '2026-01-01', '2026-01-01');",
        ).unwrap();
        assert!(delete(&root, "01.md", "S001", "delete-task").is_err());
        assert!(root.join("result.mp4").exists());
        database(&root)
            .unwrap()
            .execute(
                "UPDATE batch_job_items SET applied_at = '2026-01-01' WHERE item_id = 'item'",
                [],
            )
            .unwrap();
        delete(&root, "01.md", "S001", "delete-task").unwrap();
        let file: Option<String> = database(&root)
            .unwrap()
            .query_row(
                "SELECT local_file FROM batch_job_items WHERE item_id = 'item'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(file.is_none());
        assert!(!root.join("result.mp4").exists());
    }

    #[test]
    fn delete_generation_readonly_video_keeps_history() {
        let temp = tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        deletion_fixture(&root, "completed", Some("result.mp4"));
        let path = root.join("result.mp4");
        fs::write(&path, b"video").unwrap();
        let original = fs::metadata(&path).unwrap().permissions();
        let mut readonly = original.clone();
        readonly.set_readonly(true);
        fs::set_permissions(&path, readonly).unwrap();
        let result = delete(&root, "01.md", "S001", "delete-task");
        fs::set_permissions(&path, original).unwrap();
        assert!(result.is_err());
        assert_eq!(fs::read(path).unwrap(), b"video");
        assert_eq!(history(&root, "01.md", "S001").unwrap().len(), 1);
    }

    #[test]
    fn resolves_short_resolution_labels_against_current_list() {
        let list = vec!["480p竖(480*864)".into(), "480p横(864*480)".into()];
        assert_eq!(
            resolve_resolution("480p横", &list).unwrap(),
            "480p横(864*480)"
        );
        assert_eq!(
            resolve_resolution("480p横(864*480)", &list).unwrap(),
            "480p横(864*480)"
        );
        assert_eq!(resolve_resolution("", &list).unwrap(), "480p竖(480*864)");
        assert!(resolve_resolution("999p", &list).is_err());
    }

    fn request(stream: &mut TcpStream) -> String {
        let mut bytes = Vec::new();
        let mut buffer = [0_u8; 4096];
        loop {
            let count = stream.read(&mut buffer).unwrap();
            if count == 0 {
                break;
            }
            bytes.extend_from_slice(&buffer[..count]);
            if let Some(split) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
                let headers = String::from_utf8_lossy(&bytes[..split + 4]);
                let length = headers
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length: ")
                            .map(str::to_owned)
                    })
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(0);
                if bytes.len() >= split + 4 + length {
                    break;
                }
            }
        }
        String::from_utf8(bytes).unwrap()
    }

    fn respond(stream: &mut TcpStream, content_type: &str, body: &[u8]) {
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .unwrap();
        stream.write_all(body).unwrap();
    }

    fn fixture_settings(submit_url: &str) -> GenerationSettings {
        GenerationSettings {
            profile_id: "fixture".into(),
            platform_type: "autodl".into(),
            submit_url: submit_url.into(),
            query_url: "https://example.test/result/{task_id}".into(),
            resolutions: vec!["768p横(1376*768)".into()],
            model: String::new(),
            audio: true,
            watermark: false,
            authorization: String::new(),
            ..Default::default()
        }
    }

    #[test]
    fn video_names_use_the_episode_document_number() {
        for (document, expected) in [
            ("01 测试.md", "0001 S007_20260913-222911"),
            ("episodes/2 测试.md", "0002 S007_20260913-222911"),
            ("episodes/123 测试.md", "0123 S007_20260913-222911"),
            ("episodes/10000 测试.md", "10000 S007_20260913-222911"),
            ("01 目录/episode.md", "0001 S007_20260913-222911"),
            (
                "episodes/0001-殿前归信/剧本.md",
                "0001 S007_20260913-222911",
            ),
            ("episodes/未编号/剧本.md", "S007_20260913-222911"),
        ] {
            assert_eq!(
                video_stem(Path::new(document), "S007", "20260913-222911"),
                expected
            );
        }
    }

    #[test]
    fn concurrent_download_of_the_same_result_reuses_the_existing_file() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("0001 S001_20260918-010203.mp4");
        fs::write(&target, b"same-video").unwrap();
        let mut temp = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
        temp.write_all(b"same-video").unwrap();

        let filename = persist_download(
            temp,
            dir.path(),
            "0001 S001_20260918-010203",
            "12345678-task",
        )
        .unwrap();

        assert_eq!(filename, "0001 S001_20260918-010203.mp4");
        assert_eq!(fs::read(target).unwrap(), b"same-video");
        assert!(!dir
            .path()
            .join("0001 S001_20260918-010203_12345678.mp4")
            .exists());
    }

    #[test]
    fn colliding_download_with_different_contents_uses_a_task_suffix() {
        let dir = tempdir().unwrap();
        fs::write(
            dir.path().join("0001 S001_20260918-010203.mp4"),
            b"other-video",
        )
        .unwrap();
        let mut temp = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
        temp.write_all(b"new-video").unwrap();

        let filename = persist_download(
            temp,
            dir.path(),
            "0001 S001_20260918-010203",
            "12345678-task",
        )
        .unwrap();

        assert_eq!(filename, "0001 S001_20260918-010203_12345678.mp4");
        assert_eq!(fs::read(dir.path().join(&filename)).unwrap(), b"new-video");
    }

    #[test]
    fn migrates_generation_history_without_recorded_media_references() {
        let project = tempdir().unwrap();
        let metadata = project.path().join(".drama-craft");
        fs::create_dir_all(&metadata).unwrap();
        {
            let connection = Connection::open(metadata.join(DATABASE_NAME)).unwrap();
            connection
                .execute_batch(
                    "CREATE TABLE generations (
                       task_id TEXT PRIMARY KEY,
                       document TEXT NOT NULL,
                       shot_id TEXT NOT NULL,
                       status TEXT NOT NULL,
                       prompt TEXT NOT NULL,
                       duration INTEGER NOT NULL,
                       resolution TEXT NOT NULL,
                       seed INTEGER,
                       remote_url TEXT,
                       local_file TEXT,
                       error TEXT,
                       created_at TEXT NOT NULL,
                       updated_at TEXT NOT NULL
                     );
                     INSERT INTO generations
                       (task_id, document, shot_id, status, prompt, duration, resolution,
                        seed, remote_url, local_file, error, created_at, updated_at)
                     VALUES
                       ('legacy-1', '01 测试.md', 'S001', 'completed', '旧提示词', 5,
                        '480p横(864*480)', NULL, NULL, 'legacy.mp4', NULL,
                        '2026-01-01T00:00:00+08:00', '2026-01-01T00:00:00+08:00');",
                )
                .unwrap();
        }

        let records = history(project.path(), "01 测试.md", "S001").unwrap();
        assert_eq!(records.len(), 1);
        assert!(records[0].image_refs.is_empty());
        assert!(records[0].audio_refs.is_empty());
    }

    #[test]
    fn submits_polls_downloads_and_keeps_history() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut submit, _) = listener.accept().unwrap();
            let submitted = request(&mut submit);
            assert!(submitted.starts_with("POST /submit "));
            assert!(submitted
                .to_ascii_lowercase()
                .contains("authorization: token fixture"));
            assert!(submitted.contains("data:image/png;base64,"));
            let body: Value =
                serde_json::from_str(submitted.split_once("\r\n\r\n").unwrap().1).unwrap();
            assert_eq!(body["seed"], 548628410878779_i64);
            assert_eq!(
                body["ref_audio_0"],
                format!(
                    "data:audio/mpeg;base64,{}",
                    STANDARD.encode(b"synthetic-audio")
                )
            );
            assert!(body.get("authorization").is_none());
            respond(
                &mut submit,
                "application/json",
                br#"{"code":"Success","data":{"task_id":"task-1","status":"queued"}}"#,
            );

            let (mut poll, _) = listener.accept().unwrap();
            assert!(request(&mut poll).starts_with("GET /result/task-1 "));
            let body = format!(
                "{{\"code\":\"Success\",\"data\":{{\"status\":\"completed\",\"results\":[{{\"url\":\"http://{address}/video.mp4\",\"type\":\"video\",\"file_type\":\"mp4\"}}]}}}}"
            );
            respond(&mut poll, "application/json", body.as_bytes());

            let (mut video, _) = listener.accept().unwrap();
            assert!(request(&mut video).starts_with("GET /video.mp4 "));
            respond(&mut video, "video/mp4", b"synthetic-video");
        });

        let project = tempfile::tempdir().unwrap();
        let root = storage::canonical_directory(project.path()).unwrap();
        storage::create_document(&root, "01 测试.md", "# S0001 测试\n").unwrap();
        fs::write(root.join("frame.png"), b"synthetic-image").unwrap();
        fs::write(root.join("voice.mp3"), b"synthetic-audio").unwrap();
        let submit_url = format!("http://{address}/submit");
        let settings = GenerationSettings {
            profile_id: "fixture".into(),
            platform_type: "autodl".into(),
            submit_url: submit_url.clone(),
            query_url: format!("http://{address}/result/{{task_id}}"),
            resolutions: vec!["768p横(1376*768)".into()],
            model: String::new(),
            audio: true,
            watermark: false,
            authorization: "Token fixture".into(),
            ..Default::default()
        };
        let record = tauri::async_runtime::block_on(submit(
            &root,
            &settings,
            GenerationInput {
                document: "01 测试.md".into(),
                shot_id: "S0001".into(),
                prompt: "向前走".into(),
                duration: 5,
                resolution: "768p横(1376*768)".into(),
                seed: Some(548628410878779),
                image_refs: vec!["frame.png".into()],
                audio_refs: vec!["voice.mp3".into()],
                task_mode: None,
            },
        ))
        .unwrap();
        assert_eq!(record.status, "queued");
        assert_eq!(
            task_provider(&root, "task-1").unwrap(),
            Some(("fixture".into(), submit_url))
        );
        assert_eq!(task_provider(&root, "legacy-task").unwrap(), None);
        let completed =
            tauri::async_runtime::block_on(poll(&root, &settings, &record.task_id)).unwrap();
        assert_eq!(completed.status, "completed");
        let file = completed.local_file.unwrap();
        assert!(file.starts_with("0001 S0001_"), "{file}");
        assert!(file.ends_with(".mp4"), "{file}");
        assert_eq!(fs::read(root.join(&file)).unwrap(), b"synthetic-video");
        let records = history(&root, "01 测试.md", "S0001").unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].prompt, "向前走");
        assert_eq!(records[0].image_refs, vec!["frame.png"]);
        assert_eq!(records[0].audio_refs, vec!["voice.mp3"]);
        server.join().unwrap();
    }

    fn post_to_workflow(workflow: &str, audio_refs: Vec<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let expected = workflow.to_owned();
        let server = thread::spawn(move || {
            let (mut submit, _) = listener.accept().unwrap();
            assert!(request(&mut submit).starts_with(&format!("POST {expected} ")));
            respond(
                &mut submit,
                "application/json",
                br#"{"code":"Success","data":{"task_id":"task-custom","status":"queued"}}"#,
            );
        });

        let project = tempfile::tempdir().unwrap();
        let root = storage::canonical_directory(project.path()).unwrap();
        storage::create_document(&root, "01 测试.md", "# S001 测试\n").unwrap();
        fs::write(root.join("frame.png"), b"synthetic-image").unwrap();
        if !audio_refs.is_empty() {
            fs::write(root.join("voice.mp3"), b"synthetic-audio").unwrap();
        }
        let settings = GenerationSettings {
            profile_id: "fixture".into(),
            platform_type: "autodl".into(),
            submit_url: format!(
                "http://{address}/api/v1/comfyui/comfyui_workflow/minimax_h3_zm_u30"
            ),
            query_url: format!("http://{address}/result/{{task_id}}"),
            resolutions: vec!["768p横(1376*768)".into()],
            model: String::new(),
            audio: true,
            watermark: false,
            authorization: String::new(),
            ..Default::default()
        };
        tauri::async_runtime::block_on(submit(
            &root,
            &settings,
            GenerationInput {
                document: "01 测试.md".into(),
                shot_id: "S001".into(),
                prompt: "向前走".into(),
                duration: 5,
                resolution: "768p横(1376*768)".into(),
                seed: None,
                image_refs: vec!["frame.png".into()],
                audio_refs,
                task_mode: None,
            },
        ))
        .unwrap();
        server.join().unwrap();
    }

    #[test]
    fn submits_h3_803_seed_resolution_and_optional_audio_without_rerouting() {
        for audio_count in [0, 3] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let server = thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let submitted = request(&mut stream);
                assert!(
                    submitted.starts_with("POST /api/v1/comfyui/comfyui_workflow/minimax_h3_803 ")
                );
                let body: Value =
                    serde_json::from_str(submitted.split_once("\r\n\r\n").unwrap().1).unwrap();
                assert_eq!(body["seed"], 803);
                assert_eq!(body["resolution"], "1088p竖(1088*1920)");
                assert_eq!(body["duration"], 15);
                assert!(body.get("ref_image_8").is_some());
                assert!(body.get("ref_image_9").is_none());
                for index in 0..audio_count {
                    assert!(body[format!("ref_audio_{index}")]
                        .as_str()
                        .unwrap()
                        .starts_with("data:audio/mpeg;base64,"));
                }
                assert!(body.get(format!("ref_audio_{audio_count}")).is_none());
                respond(
                    &mut stream,
                    "application/json",
                    br#"{"code":"Success","data":{"task_id":"task-803","status":"queued"}}"#,
                );
            });
            let project = tempfile::tempdir().unwrap();
            let root = storage::canonical_directory(project.path()).unwrap();
            storage::create_document(&root, "01 测试.md", "# S0001 测试\n").unwrap();
            fs::write(root.join("frame.png"), b"synthetic-image").unwrap();
            fs::write(root.join("voice.mp3"), b"synthetic-audio").unwrap();
            let mut settings = fixture_settings(&format!(
                "http://{address}/api/v1/comfyui/comfyui_workflow/minimax_h3_803"
            ));
            settings.resolutions = vec!["1088p竖(1088*1920)".into()];
            let record = tauri::async_runtime::block_on(submit(
                &root,
                &settings,
                GenerationInput {
                    document: "01 测试.md".into(),
                    shot_id: "S0001".into(),
                    prompt: "向前走".into(),
                    duration: 15,
                    resolution: "1088p竖".into(),
                    seed: Some(803),
                    image_refs: vec!["frame.png".into(); 9],
                    audio_refs: vec!["voice.mp3".into(); audio_count],
                    task_mode: None,
                },
            ))
            .unwrap();
            assert_eq!(record.seed, Some(803));
            assert_eq!(record.resolution, "1088p竖(1088*1920)");
            assert_eq!(
                history(&root, "01 测试.md", "S0001").unwrap()[0].seed,
                Some(803)
            );
            server.join().unwrap();
        }
    }

    #[test]
    fn submit_u30_without_audio_uses_configured_endpoint() {
        post_to_workflow("/api/v1/comfyui/comfyui_workflow/minimax_h3_zm_u30", vec![]);
    }

    #[test]
    fn submit_u30_with_audio_uses_configured_endpoint() {
        post_to_workflow(
            "/api/v1/comfyui/comfyui_workflow/minimax_h3_zm_u30",
            vec!["voice.mp3".into()],
        );
    }

    #[test]
    fn media_body_encodes_audio_video_bytes_and_rejects_escape() {
        let project = tempfile::tempdir().unwrap();
        let root = storage::canonical_directory(project.path()).unwrap();
        storage::create_document(&root, "episode.md", "# S001\n").unwrap();
        for (file, mime) in [
            ("sample.mp3", "audio/mpeg"),
            ("sample.wav", "audio/wav"),
            ("sample.flac", "audio/flac"),
            ("sample.mp4", "video/mp4"),
        ] {
            fs::write(root.join(file), [0, 1, 2, 254, 255]).unwrap();
            assert_eq!(
                api_media(&root, "episode.md", file).unwrap(),
                format!("data:{mime};base64,AAEC/v8=")
            );
        }
        assert!(api_media(&root, "episode.md", "../outside.mp3").is_err());
    }

    #[test]
    fn submits_polls_downloads_qianwen_happywan_reference_mode() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut submit_stream, _) = listener.accept().unwrap();
            let submitted = request(&mut submit_stream);
            assert!(submitted
                .starts_with("POST /api/v1/services/aigc/video-generation/video-synthesis "));
            let lower = submitted.to_ascii_lowercase();
            assert!(lower.contains("authorization: bearer sk-ws-synthetic"));
            assert!(lower.contains("x-dashscope-async: enable"));
            assert!(!lower.contains("x-dashscope-ossresourceresolve"));
            let body: Value =
                serde_json::from_str(submitted.split_once("\r\n\r\n").unwrap().1).unwrap();
            assert_eq!(body["model"], "happywan-prime");
            assert_eq!(
                body["input"]["prompt"],
                "以 @图1 作为首帧，使用 @音频1 音色。"
            );
            let media = body["input"]["media"].as_array().unwrap();
            assert_eq!(media.len(), 2);
            assert_eq!(media[0]["type"], "reference_image");
            assert!(media[0]["url"]
                .as_str()
                .unwrap()
                .starts_with("data:image/png;base64,"));
            assert_eq!(media[1]["type"], "reference_audio");
            assert!(media[1]["url"]
                .as_str()
                .unwrap()
                .starts_with("data:audio/wav;base64,"));
            assert_eq!(body["parameters"]["reference_task_type"], "reference");
            assert_eq!(body["parameters"]["resolution"], "720P");
            assert_eq!(body["parameters"]["ratio"], "16:9");
            assert_eq!(body["parameters"]["duration"], 12);
            assert_eq!(body["parameters"]["audio"], true);
            assert_eq!(body["parameters"]["watermark"], false);
            assert!(body["parameters"].get("seed").is_none());
            respond(
                &mut submit_stream,
                "application/json",
                br#"{"request_id":"req-1","output":{"task_id":"hw-task-1","task_status":"PENDING"}}"#,
            );

            let (mut poll_running, _) = listener.accept().unwrap();
            let poll1 = request(&mut poll_running);
            assert!(poll1.starts_with("GET /api/v1/tasks/hw-task-1 "));
            assert!(poll1
                .to_ascii_lowercase()
                .contains("authorization: bearer sk-ws-synthetic"));
            respond(
                &mut poll_running,
                "application/json",
                br#"{"request_id":"req-2","output":{"task_id":"hw-task-1","task_status":"RUNNING"}}"#,
            );

            let (mut poll_done, _) = listener.accept().unwrap();
            assert!(request(&mut poll_done).starts_with("GET /api/v1/tasks/hw-task-1 "));
            let body = format!(
                "{{\"request_id\":\"req-3\",\"output\":{{\"task_id\":\"hw-task-1\",\"task_status\":\"SUCCEEDED\",\"video_url\":\"http://{address}/oss/video.mp4?Expires=123\"}}}}"
            );
            respond(&mut poll_done, "application/json", body.as_bytes());

            let (mut video, _) = listener.accept().unwrap();
            let download_req = request(&mut video);
            assert!(download_req.starts_with("GET /oss/video.mp4?Expires=123 "));
            assert!(
                !download_req.to_ascii_lowercase().contains("authorization:"),
                "OSS download must not carry Authorization header: {download_req}"
            );
            respond(&mut video, "video/mp4", b"happywan-video");
        });

        let project = tempfile::tempdir().unwrap();
        let root = storage::canonical_directory(project.path()).unwrap();
        storage::create_document(&root, "0001 示例.md", "# S0001 测试\n").unwrap();
        fs::write(root.join("frame.png"), b"synthetic-image").unwrap();
        fs::write(root.join("voice.wav"), b"synthetic-audio").unwrap();
        let settings = GenerationSettings {
            profile_id: "hw-profile".into(),
            platform_type: "qianwen".into(),
            submit_url: format!(
                "http://{address}/api/v1/services/aigc/video-generation/video-synthesis"
            ),
            query_url: format!("http://{address}/api/v1/tasks/{{task_id}}"),
            resolutions: vec!["720P横(16:9)".into(), "1080P竖(9:16)".into()],
            model: "happywan-prime".into(),
            audio: true,
            watermark: false,
            authorization: "sk-ws-synthetic".into(),
            ..Default::default()
        };
        let record = tauri::async_runtime::block_on(submit(
            &root,
            &settings,
            GenerationInput {
                document: "0001 示例.md".into(),
                shot_id: "S0001".into(),
                prompt: "以 @图1 作为首帧，使用 @音频1 音色。".into(),
                duration: 12,
                resolution: "720p横".into(),
                seed: Some(999),
                image_refs: vec!["frame.png".into()],
                audio_refs: vec!["voice.wav".into()],
                task_mode: Some("reference".into()),
            },
        ))
        .unwrap();
        assert_eq!(record.status, "pending");
        assert_eq!(record.resolution, "720P横(16:9)");
        assert_eq!(record.seed, None);

        let running =
            tauri::async_runtime::block_on(poll(&root, &settings, &record.task_id)).unwrap();
        assert_eq!(running.status, "running");

        let completed =
            tauri::async_runtime::block_on(poll(&root, &settings, &record.task_id)).unwrap();
        assert_eq!(completed.status, "completed");
        let file = completed.local_file.unwrap();
        assert_eq!(fs::read(root.join(&file)).unwrap(), b"happywan-video");
        server.join().unwrap();
    }

    #[test]
    fn qianwen_happywan_first_frame_oss_header_and_terminal_statuses() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            // 1. first_frame with oss:// URL
            let (mut s1, _) = listener.accept().unwrap();
            let req1 = request(&mut s1);
            assert!(req1
                .to_ascii_lowercase()
                .contains("x-dashscope-ossresourceresolve: enable"));
            let body1: Value =
                serde_json::from_str(req1.split_once("\r\n\r\n").unwrap().1).unwrap();
            assert_eq!(body1["parameters"]["reference_task_type"], "auto");
            assert_eq!(body1["parameters"]["duration"], -1);
            assert_eq!(body1["input"]["media"][0]["type"], "first_frame");
            assert_eq!(
                body1["input"]["media"][0]["url"],
                "oss://dashscope-instant/demo/frame.png"
            );
            respond(
                &mut s1,
                "application/json",
                br#"{"request_id":"r1","output":{"task_id":"hw-ff","task_status":"PENDING"}}"#,
            );

            // 2. Poll FAILED (HTTP 200)
            let (mut p1, _) = listener.accept().unwrap();
            let _ = request(&mut p1);
            respond(
                &mut p1,
                "application/json",
                br#"{"request_id":"r2","output":{"task_id":"hw-ff","task_status":"FAILED","code":"InvalidParameter","message":"bad input"}}"#,
            );

            // 3. Text-only submit -> CANCELED -> UNKNOWN
            let (mut s2, _) = listener.accept().unwrap();
            let req2 = request(&mut s2);
            let body2: Value =
                serde_json::from_str(req2.split_once("\r\n\r\n").unwrap().1).unwrap();
            assert!(body2["input"].get("media").is_none());
            assert_eq!(body2["parameters"]["reference_task_type"], "auto");
            respond(
                &mut s2,
                "application/json",
                br#"{"request_id":"r3","output":{"task_id":"hw-t2v","task_status":"PENDING"}}"#,
            );

            let (mut p2, _) = listener.accept().unwrap();
            let _ = request(&mut p2);
            respond(
                &mut p2,
                "application/json",
                br#"{"request_id":"r4","output":{"task_id":"hw-t2v","task_status":"CANCELED"}}"#,
            );

            let (mut p3, _) = listener.accept().unwrap();
            let _ = request(&mut p3);
            respond(
                &mut p3,
                "application/json",
                br#"{"request_id":"r5","output":{"task_id":"hw-t2v","task_status":"UNKNOWN"}}"#,
            );
        });

        let project = tempfile::tempdir().unwrap();
        let root = storage::canonical_directory(project.path()).unwrap();
        storage::create_document(&root, "0001 示例.md", "# S0001\n").unwrap();
        fs::write(root.join("frame.png"), b"img").unwrap();
        fs::write(root.join("voice.flac"), b"flac").unwrap();
        let settings = GenerationSettings {
            profile_id: "hw".into(),
            platform_type: "qianwen".into(),
            submit_url: format!("http://{address}/submit"),
            query_url: format!("http://{address}/tasks/{{task_id}}"),
            resolutions: vec!["720P自适应(adaptive)".into()],
            model: "happywan".into(),
            audio: true,
            watermark: false,
            authorization: "Bearer sk-sp-synthetic".into(),
            ..Default::default()
        };

        // Reject flac audio and mixing first_frame with audio
        assert!(tauri::async_runtime::block_on(submit(
            &root,
            &settings,
            GenerationInput {
                document: "0001 示例.md".into(),
                shot_id: "S0001".into(),
                prompt: "测试".into(),
                duration: 5,
                resolution: "720P".into(),
                seed: None,
                image_refs: vec!["frame.png".into()],
                audio_refs: vec!["voice.flac".into()],
                task_mode: None,
            },
        ))
        .is_err());
        assert!(tauri::async_runtime::block_on(submit(
            &root,
            &settings,
            GenerationInput {
                document: "0001 示例.md".into(),
                shot_id: "S0001".into(),
                prompt: "测试".into(),
                duration: 5,
                resolution: "720P".into(),
                seed: None,
                image_refs: vec!["frame.png".into()],
                audio_refs: vec!["voice.wav".into()],
                task_mode: Some("first_frame".into()),
            },
        ))
        .is_err());

        // first_frame with oss:// URL and duration -1
        let ff = tauri::async_runtime::block_on(submit(
            &root,
            &settings,
            GenerationInput {
                document: "0001 示例.md".into(),
                shot_id: "S0001".into(),
                prompt: "镜头缓推".into(),
                duration: -1,
                resolution: "720P".into(),
                seed: None,
                image_refs: vec!["oss://dashscope-instant/demo/frame.png".into()],
                audio_refs: vec![],
                task_mode: Some("first_frame".into()),
            },
        ))
        .unwrap();
        let failed = tauri::async_runtime::block_on(poll(&root, &settings, &ff.task_id)).unwrap();
        assert_eq!(failed.status, "failed");
        assert!(failed
            .error
            .as_deref()
            .unwrap()
            .contains("InvalidParameter"));

        // Text-only submit -> CANCELED -> UNKNOWN
        let t2v = tauri::async_runtime::block_on(submit(
            &root,
            &settings,
            GenerationInput {
                document: "0001 示例.md".into(),
                shot_id: "S0001".into(),
                prompt: "空镜夜景".into(),
                duration: 6,
                resolution: "720P自适应(adaptive)".into(),
                seed: None,
                image_refs: vec![],
                audio_refs: vec![],
                task_mode: None,
            },
        ))
        .unwrap();
        let canceled =
            tauri::async_runtime::block_on(poll(&root, &settings, &t2v.task_id)).unwrap();
        assert_eq!(canceled.status, "cancelled");
        let unknown = tauri::async_runtime::block_on(poll(&root, &settings, &t2v.task_id)).unwrap();
        assert_eq!(unknown.status, "failed");
        assert!(unknown.error.as_deref().unwrap().contains("UNKNOWN"));

        server.join().unwrap();
    }

    #[test]
    fn qianwen_wan30_video_uses_prompt_extend_and_first_last_frame() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut s1, _) = listener.accept().unwrap();
            let req1 = request(&mut s1);
            let body1: Value =
                serde_json::from_str(req1.split_once("\r\n\r\n").unwrap().1).unwrap();
            assert_eq!(body1["model"], "wan3.0-video");
            assert_eq!(body1["parameters"]["prompt_extend"], true);
            assert!(body1["parameters"].get("reference_task_type").is_none());
            assert_eq!(body1["input"]["media"][0]["type"], "first_frame");
            assert_eq!(body1["input"]["media"][1]["type"], "last_frame");
            respond(
                &mut s1,
                "application/json",
                br#"{"request_id":"r-wan3","output":{"task_id":"wan3-task","task_status":"PENDING"}}"#,
            );
        });

        let project = tempfile::tempdir().unwrap();
        let root = storage::canonical_directory(project.path()).unwrap();
        storage::create_document(&root, "0001 示例.md", "# S0001\n").unwrap();
        fs::write(root.join("first.png"), b"first").unwrap();
        fs::write(root.join("last.png"), b"last").unwrap();
        let settings = GenerationSettings {
            profile_id: "wan3".into(),
            platform_type: "qianwen".into(),
            submit_url: format!("http://{address}/video-synthesis"),
            query_url: format!("http://{address}/tasks/{{task_id}}"),
            resolutions: vec!["720P横(16:9)".into()],
            model: "wan3.0-video".into(),
            audio: true,
            watermark: false,
            prompt_extend: true,
            authorization: "sk-ws-wan3".into(),
            ..Default::default()
        };

        // Duration >30s is rejected for wan3.0-video
        assert!(tauri::async_runtime::block_on(submit(
            &root,
            &settings,
            GenerationInput {
                document: "0001 示例.md".into(),
                shot_id: "S0001".into(),
                prompt: "过长测试".into(),
                duration: 35,
                resolution: "720P横(16:9)".into(),
                seed: None,
                image_refs: vec!["first.png".into()],
                audio_refs: vec![],
                task_mode: None,
            },
        ))
        .is_err());

        // 2-image first_frame + last_frame succeeds and sends prompt_extend=true
        let record = tauri::async_runtime::block_on(submit(
            &root,
            &settings,
            GenerationInput {
                document: "0001 示例.md".into(),
                shot_id: "S0001".into(),
                prompt: "首尾帧过渡".into(),
                duration: 15,
                resolution: "720P横(16:9)".into(),
                seed: None,
                image_refs: vec!["first.png".into(), "last.png".into()],
                audio_refs: vec![],
                task_mode: Some("first_frame".into()),
            },
        ))
        .unwrap();
        assert_eq!(record.task_id, "wan3-task");
        server.join().unwrap();
    }

    #[test]
    fn submits_uploads_polls_and_downloads_xiaoyunque_full_cycle() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            // 1-3: upload 2 images and 1 audio via multipart/form-data
            for (expected_idx, expected_file) in [
                ("img_1", "shot_frame.png"),
                ("img_2", "char_role.jpg"),
                ("aud_1", "voice_ref.wav"),
            ] {
                let (mut conn, _) = listener.accept().unwrap();
                let req = request(&mut conn);
                assert!(req.starts_with("POST /api/biz/v1/skill/upload_file "));
                assert!(req
                    .to_ascii_lowercase()
                    .contains("authorization: bearer xyq-test-ak"));
                assert!(req
                    .to_ascii_lowercase()
                    .contains("multipart/form-data; boundary="));
                assert!(req.contains(&format!("name=\"file\"; filename=\"{expected_file}\"")));
                let body = format!(
                    r#"{{"ret":"0","errmsg":"","log_id":"u-{expected_idx}","data":{{"pippit_asset_id":"asset_{expected_idx}"}}}}"#
                );
                respond(&mut conn, "application/json", body.as_bytes());
            }

            // 4: submit_run
            let (mut submit_conn, _) = listener.accept().unwrap();
            let submit_req = request(&mut submit_conn);
            assert!(submit_req.starts_with("POST /api/biz/v1/skill/submit_run "));
            let submit_body: Value =
                serde_json::from_str(submit_req.split_once("\r\n\r\n").unwrap().1).unwrap();
            assert_eq!(submit_body["agent_name"], "pippit_video_part_agent");
            assert_eq!(
                submit_body["message"],
                submit_body["video_part_tool_param"]["prompt"]
            );
            assert_eq!(
                submit_body["asset_ids"],
                json!(["asset_img_1", "asset_img_2", "asset_aud_1"])
            );
            assert_eq!(submit_body["video_part_tool_param"]["model"], "MiniMax-H3");
            assert_eq!(submit_body["video_part_tool_param"]["duration_sec"], 10);
            assert_eq!(submit_body["video_part_tool_param"]["ratio"], "16:9");
            assert_eq!(submit_body["video_part_tool_param"]["resolution"], "720p");
            assert!(submit_body["video_part_tool_param"]
                .get("generate_type")
                .is_none());
            respond(
                &mut submit_conn,
                "application/json",
                br#"{"ret":"0","errmsg":"","log_id":"s-1","data":{"run":{"run_id":"run_001","thread_id":"thread_001","state":1},"web_thread_link":"https://www.pippit.com/agent/thread/thread_001"}}"#,
            );

            // 5: first poll -> run_state: 2 (running)
            let (mut p1, _) = listener.accept().unwrap();
            let p1_req = request(&mut p1);
            assert!(p1_req.starts_with("POST /api/biz/v1/agent/query_generate_video_result "));
            let p1_body: Value =
                serde_json::from_str(p1_req.split_once("\r\n\r\n").unwrap().1).unwrap();
            assert_eq!(p1_body["thread_id"], "thread_001");
            assert_eq!(p1_body["run_id"], "run_001");
            respond(
                &mut p1,
                "application/json",
                br#"{"ret":"0","errmsg":"","log_id":"q-1","data":{"thread_id":"thread_001","run_id":"run_001","run_state":2}}"#,
            );

            // 6: second poll -> run_state: "3" (completed) + video_urls
            let (mut p2, _) = listener.accept().unwrap();
            let _ = request(&mut p2);
            let done_body = format!(
                r#"{{"ret":"0","errmsg":"","log_id":"q-2","data":{{"thread_id":"thread_001","run_id":"run_001","run_state":"3","video_urls":["http://{address}/cdn/xyq.mp4"]}}}}"#
            );
            respond(&mut p2, "application/json", done_body.as_bytes());

            // 7: download video MUST NOT include Authorization header
            let (mut dl, _) = listener.accept().unwrap();
            let dl_req = request(&mut dl);
            assert!(dl_req.starts_with("GET /cdn/xyq.mp4 "));
            assert!(!dl_req.to_ascii_lowercase().contains("authorization:"));
            respond(&mut dl, "video/mp4", b"xyq-video-bytes");

            // 8: first_frame submit -> generate_type: 1 (cached upload reused!)
            let (mut ff_conn, _) = listener.accept().unwrap();
            let ff_req = request(&mut ff_conn);
            let ff_body: Value =
                serde_json::from_str(ff_req.split_once("\r\n\r\n").unwrap().1).unwrap();
            assert_eq!(ff_body["video_part_tool_param"]["generate_type"], 1);
            respond(
                &mut ff_conn,
                "application/json",
                br#"{"ret":"0","errmsg":"","log_id":"s-2","data":{"run":{"run_id":"run_002","thread_id":"thread_002","state":1}}}"#,
            );

            // 9: poll failed with fail_reason 11001
            let (mut p3, _) = listener.accept().unwrap();
            let _ = request(&mut p3);
            respond(
                &mut p3,
                "application/json",
                r#"{"ret":"0","errmsg":"","log_id":"q-3","data":{"thread_id":"thread_002","run_id":"run_002","run_state":4,"fail_reason":{"code":"11001","message":"积分不足"}}}"#.as_bytes(),
            );
        });

        let project = tempfile::tempdir().unwrap();
        let root = storage::canonical_directory(project.path()).unwrap();
        storage::create_document(&root, "0001 示例.md", "# S0001\n").unwrap();
        fs::write(root.join("shot_frame.png"), b"unique-xyq-png-1").unwrap();
        fs::write(root.join("char_role.jpg"), b"unique-xyq-jpg-2").unwrap();
        fs::write(root.join("voice_ref.wav"), b"unique-xyq-wav-3").unwrap();

        let settings = GenerationSettings {
            profile_id: "xyq-h3".into(),
            provider_id: "p-xyq".into(),
            platform_type: "xiaoyunque".into(),
            submit_url: format!("http://{address}/api/biz/v1/skill/submit_run"),
            query_url: format!("http://{address}/api/biz/v1/agent/query_generate_video_result"),
            upload_url: format!("http://{address}/api/biz/v1/skill/upload_file"),
            resolutions: vec!["720p横(16:9)".into()],
            model: "MiniMax-H3".into(),
            authorization: "xyq-test-ak".into(),
            ..Default::default()
        };

        let submitted = tauri::async_runtime::block_on(submit(
            &root,
            &settings,
            GenerationInput {
                document: "0001 示例.md".into(),
                shot_id: "S0001".into(),
                prompt: "大殿对峙。".into(),
                duration: 10,
                resolution: "720p横".into(),
                seed: None,
                image_refs: vec!["shot_frame.png".into(), "char_role.jpg".into()],
                audio_refs: vec!["voice_ref.wav".into()],
                task_mode: Some("reference".into()),
            },
        ))
        .unwrap();
        assert_eq!(submitted.task_id, "run_001");
        assert_eq!(submitted.status, "queued");
        let saved_ctx = task_remote_context(&root, "run_001").unwrap().unwrap();
        assert_eq!(saved_ctx["threadId"], "thread_001");

        let running = tauri::async_runtime::block_on(poll(&root, &settings, "run_001")).unwrap();
        assert_eq!(running.status, "running");

        let completed = tauri::async_runtime::block_on(poll(&root, &settings, "run_001")).unwrap();
        assert_eq!(completed.status, "completed");
        let file = completed.local_file.unwrap();
        assert_eq!(fs::read(root.join(&file)).unwrap(), b"xyq-video-bytes");

        // Second submit reuses cached asset_img_1 + uses generate_type=1
        let ff_submitted = tauri::async_runtime::block_on(submit(
            &root,
            &settings,
            GenerationInput {
                document: "0001 示例.md".into(),
                shot_id: "S0001".into(),
                prompt: "首帧模式。".into(),
                duration: 5,
                resolution: "720p横(16:9)".into(),
                seed: None,
                image_refs: vec!["shot_frame.png".into()],
                audio_refs: vec![],
                task_mode: Some("first_frame".into()),
            },
        ))
        .unwrap();
        let failed =
            tauri::async_runtime::block_on(poll(&root, &settings, &ff_submitted.task_id)).unwrap();
        assert_eq!(failed.status, "failed");
        assert!(failed.error.as_deref().unwrap().contains("11001"));
        assert!(failed.error.as_deref().unwrap().contains("积分不足"));
        server.join().unwrap();
    }
}

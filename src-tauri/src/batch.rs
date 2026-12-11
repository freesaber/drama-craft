use crate::audio::{self, AudioInput, AudioSettings};
use crate::generation::{self, GenerationInput, GenerationSettings, ProviderBinding};
use crate::storage::{AppError, Result};
use chrono::{DateTime, Local, SecondsFormat};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{path::Path, thread};
use uuid::Uuid;

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchJobItemInput {
    pub shot_id: String,
    pub shot_title: String,
    pub prompt: String,
    pub duration: i16,
    pub resolution: String,
    pub seed: Option<i64>,
    pub image_refs: Vec<String>,
    pub audio_refs: Vec<String>,
    pub source_task_id: Option<String>,
    #[serde(default)]
    pub task_mode: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateBatchJobInput {
    pub job_type: String,
    pub name: String,
    pub document: String,
    pub delay_hours: u8,
    pub items: Vec<BatchJobItemInput>,
    #[serde(default)]
    pub profile_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeShotInput {
    pub shot_id: String,
    pub shot_title: String,
    pub local_file: String,
    pub duration: i16,
    pub resolution: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeEpisodeInput {
    pub document: String,
    pub name: String,
    pub items: Vec<MergeShotInput>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchJobItem {
    pub item_id: String,
    pub job_id: String,
    pub shot_id: String,
    pub shot_title: String,
    pub status: String,
    pub prompt: String,
    pub duration: i16,
    pub resolution: String,
    pub seed: Option<i64>,
    pub image_refs: Vec<String>,
    pub audio_refs: Vec<String>,
    pub generation_task_id: Option<String>,
    pub submitted_at: Option<String>,
    pub local_file: Option<String>,
    pub error: Option<String>,
    pub sort_order: i64,
    pub created_at: String,
    pub updated_at: String,
    pub applied_at: Option<String>,
    pub provider: Option<ProviderBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchJob {
    pub job_id: String,
    pub job_type: String,
    pub name: String,
    pub document: String,
    pub status: String,
    pub scheduled_at: String,
    pub created_at: String,
    pub updated_at: String,
    pub item_total: i64,
    pub item_completed: i64,
    pub item_cancelled: i64,
    pub item_failed: i64,
    pub items: Vec<BatchJobItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result_file: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchAdvanceResult {
    pub submitted: Option<BatchJobItem>,
    pub jobs: Vec<BatchJob>,
}

fn now() -> String {
    Local::now().to_rfc3339_opts(SecondsFormat::Secs, false)
}

fn parse_time(value: &str) -> Result<DateTime<Local>> {
    DateTime::parse_from_rfc3339(value)
        .map(|value| value.with_timezone(&Local))
        .map_err(|e| AppError::new("input", format!("时间格式无效：{e}")))
}

fn decode_refs(raw: String) -> Vec<String> {
    serde_json::from_str(&raw).unwrap_or_default()
}

fn item_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<BatchJobItem> {
    Ok(BatchJobItem {
        item_id: row.get(0)?,
        job_id: row.get(1)?,
        shot_id: row.get(2)?,
        shot_title: row.get(3)?,
        status: row.get(4)?,
        prompt: row.get(5)?,
        duration: row.get(6)?,
        resolution: row.get(7)?,
        seed: row.get(8)?,
        image_refs: decode_refs(row.get(9)?),
        audio_refs: decode_refs(row.get(10)?),
        generation_task_id: row.get(11)?,
        submitted_at: row.get(12)?,
        local_file: row.get(13)?,
        error: row.get(14)?,
        sort_order: row.get(15)?,
        created_at: row.get(16)?,
        updated_at: row.get(17)?,
        applied_at: row.get(18)?,
        provider: generation::read_binding(row, 19)?,
        task_mode: row.get(21)?,
    })
}

const ITEM_SELECT: &str = "SELECT item_id, job_id, shot_id, shot_title, status, prompt, duration,
       resolution, seed, image_refs, audio_refs, generation_task_id, submitted_at, local_file, error,
       sort_order, created_at, updated_at, applied_at, profile_id, submit_url, task_mode
  FROM batch_job_items";

fn load_items(connection: &rusqlite::Connection, job_id: &str) -> Result<Vec<BatchJobItem>> {
    let mut statement = connection
        .prepare(&format!(
            "{ITEM_SELECT} WHERE job_id = ?1 ORDER BY sort_order ASC, created_at ASC"
        ))
        .map_err(|e| AppError::new("database", e.to_string()))?;
    let items = statement
        .query_map([job_id], item_row)
        .map_err(|e| AppError::new("database", e.to_string()))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| AppError::new("database", e.to_string()))?;
    Ok(items)
}

fn summarize(items: &[BatchJobItem]) -> (i64, i64, i64, i64) {
    let total = items.len() as i64;
    let completed = items
        .iter()
        .filter(|item| item.status == "completed")
        .count() as i64;
    let cancelled = items
        .iter()
        .filter(|item| item.status == "cancelled")
        .count() as i64;
    let failed = items
        .iter()
        .filter(|item| matches!(item.status.as_str(), "failed" | "download_failed"))
        .count() as i64;
    (total, completed, cancelled, failed)
}

fn derive_job_status(current: &str, items: &[BatchJobItem]) -> String {
    if current == "cancelled" || items.iter().all(|item| item.status == "cancelled") {
        return "cancelled".into();
    }
    if items.is_empty() {
        return current.to_owned();
    }
    let active = items
        .iter()
        .any(|item| matches!(item.status.as_str(), "pending" | "submitted" | "running"));
    if active {
        if current == "scheduled" {
            return "scheduled".into();
        }
        return "running".into();
    }
    if items
        .iter()
        .any(|item| matches!(item.status.as_str(), "failed" | "download_failed"))
    {
        return "failed".into();
    }
    if items.iter().any(|item| item.status == "completed") {
        return "completed".into();
    }
    current.to_owned()
}

fn job_from_parts(
    job_id: String,
    job_type: String,
    name: String,
    document: String,
    status: String,
    scheduled_at: String,
    created_at: String,
    updated_at: String,
    items: Vec<BatchJobItem>,
    result_file: Option<String>,
) -> BatchJob {
    let (item_total, item_completed, item_cancelled, item_failed) = summarize(&items);
    BatchJob {
        job_id,
        job_type,
        name,
        document,
        status,
        scheduled_at,
        created_at,
        updated_at,
        item_total,
        item_completed,
        item_cancelled,
        item_failed,
        items,
        result_file,
    }
}

fn load_job(connection: &rusqlite::Connection, job_id: &str) -> Result<BatchJob> {
    let (job_type, name, document, status, scheduled_at, created_at, updated_at, result_file) =
        connection
            .query_row(
                "SELECT job_type, name, document, status, scheduled_at, created_at, updated_at,
                        result_file
                   FROM batch_jobs WHERE job_id = ?1",
                [job_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, Option<String>>(7)?,
                    ))
                },
            )
            .map_err(|e| AppError::new("database", e.to_string()))?;
    let items = load_items(connection, job_id)?;
    Ok(job_from_parts(
        job_id.to_owned(),
        job_type,
        name,
        document,
        status,
        scheduled_at,
        created_at,
        updated_at,
        items,
        result_file.filter(|value| !value.is_empty()),
    ))
}

fn has_in_flight_generation(connection: &rusqlite::Connection) -> Result<bool> {
    let count: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM batch_job_items AS items
               JOIN batch_jobs AS jobs ON jobs.job_id = items.job_id
              WHERE jobs.job_type = 'generation'
                AND items.status IN ('submitted', 'running')",
            [],
            |row| row.get(0),
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    Ok(count > 0)
}

fn refresh_job_status(connection: &rusqlite::Connection, job_id: &str) -> Result<BatchJob> {
    let mut job = load_job(connection, job_id)?;
    let next = derive_job_status(&job.status, &job.items);
    if next != job.status {
        let stamp = now();
        connection
            .execute(
                "UPDATE batch_jobs SET status = ?2, updated_at = ?3 WHERE job_id = ?1",
                params![job_id, next, stamp],
            )
            .map_err(|e| AppError::new("database", e.to_string()))?;
        job.status = next;
        job.updated_at = stamp;
    }
    Ok(job)
}

fn sync_item_from_generation(
    connection: &rusqlite::Connection,
    item: &BatchJobItem,
) -> Result<Option<BatchJobItem>> {
    let Some(task_id) = item.generation_task_id.as_deref() else {
        return Ok(None);
    };
    if matches!(item.status.as_str(), "cancelled") {
        return Ok(None);
    }
    let Some((status, local_file, error)) = connection
        .query_row(
            "SELECT status, local_file, error FROM generations WHERE task_id = ?1",
            [task_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            },
        )
        .optional()
        .map_err(|e| AppError::new("database", e.to_string()))?
    else {
        return Ok(None);
    };
    let mapped = match status.to_ascii_lowercase().as_str() {
        "completed" | "success" | "succeeded" if local_file.is_some() => "completed",
        "failed" | "error" | "unknown" => "failed",
        "cancelled" | "canceled" => "cancelled",
        "download_failed" => "download_failed",
        "submitted" | "pending" | "queued" => "submitted",
        _ => "running",
    };
    if mapped == item.status
        && local_file == item.local_file
        && error.as_deref() == item.error.as_deref()
    {
        return Ok(None);
    }
    let stamp = now();
    connection
        .execute(
            "UPDATE batch_job_items
                SET status = ?2, local_file = ?3, error = ?4, updated_at = ?5
              WHERE item_id = ?1",
            params![item.item_id, mapped, local_file, error, stamp],
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    let mut next = item.clone();
    next.status = mapped.into();
    next.local_file = local_file;
    next.error = error;
    next.updated_at = stamp;
    Ok(Some(next))
}

fn sync_item_from_audio(
    connection: &rusqlite::Connection,
    item: &BatchJobItem,
) -> Result<Option<BatchJobItem>> {
    let Some(task_id) = item.generation_task_id.as_deref() else {
        return Ok(None);
    };
    if item.status == "cancelled" {
        return Ok(None);
    }
    let Some((status, local_file, error)) = connection
        .query_row(
            "SELECT status, local_file, error FROM audio_generations WHERE task_id = ?1",
            [task_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            },
        )
        .optional()
        .map_err(|e| AppError::new("database", e.to_string()))?
    else {
        return Ok(None);
    };
    let mapped = match status.to_ascii_lowercase().as_str() {
        "completed" | "success" | "succeeded" if local_file.is_some() => "completed",
        "failed" | "error" | "unknown" => "failed",
        "cancelled" | "canceled" => "cancelled",
        "download_failed" => "download_failed",
        "submitted" | "pending" | "queued" => "submitted",
        _ => "running",
    };
    if mapped == item.status
        && local_file == item.local_file
        && error.as_deref() == item.error.as_deref()
    {
        return Ok(None);
    }
    let stamp = now();
    connection.execute("UPDATE batch_job_items SET status = ?2, local_file = ?3, error = ?4, updated_at = ?5 WHERE item_id = ?1", params![item.item_id, mapped, local_file, error, stamp]).map_err(|e| AppError::new("database", e.to_string()))?;
    let mut next = item.clone();
    next.status = mapped.into();
    next.local_file = local_file;
    next.error = error;
    next.updated_at = stamp;
    Ok(Some(next))
}

fn validate_generation_item(item: &BatchJobItemInput, settings: &GenerationSettings) -> Result<()> {
    if settings.is_xiaoyunque() {
        let resolved = generation::resolve_resolution(&item.resolution, &settings.resolutions)?;
        crate::xiaoyunque::validate_input(
            &settings.model,
            &item.prompt,
            item.duration,
            &resolved,
            &item.image_refs,
            &item.audio_refs,
            item.task_mode.as_deref(),
        )
        .map_err(|err| AppError::new(&err.code, format!("{}：{}", item.shot_id, err.message)))?;
        return Ok(());
    }
    if settings.is_qianwen() {
        let wan30 = generation::is_qianwen_wan30(&settings.model);
        let max_duration = if wan30 { 30 } else { 45 };
        let max_images = if wan30 { 10 } else { 50 };
        let max_audios = if wan30 { 5 } else { 10 };
        if item.prompt.chars().count() > 25_000 {
            return Err(AppError::new(
                "input",
                format!("{} 的提示词超过 25000 字限制", item.shot_id),
            ));
        }
        if item.duration != -1 && !(2..=max_duration).contains(&item.duration) {
            return Err(AppError::new(
                "input",
                format!(
                    "{} 的时长须为 -1（智能时长）或 2—{max_duration} 秒",
                    item.shot_id
                ),
            ));
        }
        if item.image_refs.len() > max_images || item.audio_refs.len() > max_audios {
            return Err(AppError::new(
                "input",
                format!(
                    "{} 最多支持 {max_images} 张参考图、{max_audios} 段参考音频",
                    item.shot_id
                ),
            ));
        }
        let use_first_frame = item
            .task_mode
            .as_deref()
            .is_some_and(|mode| mode.eq_ignore_ascii_case("first_frame"));
        if use_first_frame
            && (!(1..=2).contains(&item.image_refs.len()) || !item.audio_refs.is_empty())
        {
            return Err(AppError::new(
                "input",
                format!(
                    "{} 首帧/首尾帧模式支持 1—2 张图片，且不能与多图或音频参考混用",
                    item.shot_id
                ),
            ));
        }
    } else {
        if item.prompt.chars().count() > 20_000 {
            return Err(AppError::new(
                "input",
                format!("{} 的生成文本超过 20000 字限制", item.shot_id),
            ));
        }
        if !(1..=15).contains(&item.duration) {
            return Err(AppError::new(
                "input",
                format!("{} 的时长须为 1—15 秒", item.shot_id),
            ));
        }
        if item.image_refs.is_empty() || item.image_refs.len() > 9 || item.audio_refs.len() > 3 {
            return Err(AppError::new(
                "input",
                format!("{} 需要 1—9 张参考图，最多 3 段参考音频", item.shot_id),
            ));
        }
    }
    Ok(())
}

pub fn create_job(
    root: &Path,
    input: CreateBatchJobInput,
    settings_for: impl Fn(Option<&ProviderBinding>) -> Result<GenerationSettings>,
) -> Result<BatchJob> {
    if !matches!(input.job_type.as_str(), "generation" | "audio") {
        return Err(AppError::new("input", "不支持的任务类型"));
    }
    if input.delay_hours > 12 {
        return Err(AppError::new("input", "延时最多 12 小时"));
    }
    if input.items.is_empty() {
        return Err(AppError::new("input", "请至少选择一个分镜"));
    }
    if input.name.trim().is_empty() {
        return Err(AppError::new("input", "任务名称不能为空"));
    }
    if input.document.trim().is_empty() {
        return Err(AppError::new("input", "缺少文档路径"));
    }
    for item in &input.items {
        if item.shot_id.trim().is_empty() {
            return Err(AppError::new("input", "分镜编号不能为空"));
        }
        if item.prompt.trim().is_empty() {
            return Err(AppError::new(
                "input",
                format!("{} 的生成文本无效", item.shot_id),
            ));
        }
        if input.job_type == "audio" {
            if item.prompt.chars().count() > 2_048 {
                return Err(AppError::new(
                    "input",
                    format!("{} 的生成文本无效", item.shot_id),
                ));
            }
            if item.shot_title.trim().is_empty() || item.audio_refs.len() != 1 {
                return Err(AppError::new(
                    "input",
                    format!("{} 缺少角色名称或音色参考", item.shot_id),
                ));
            }
        }
        if input.job_type == "generation" && item.resolution.trim().is_empty() {
            return Err(AppError::new(
                "input",
                format!("请为 {} 选择视频分辨率", item.shot_id),
            ));
        }
    }

    let stamp = now();
    let scheduled_at = (Local::now() + chrono::Duration::hours(i64::from(input.delay_hours)))
        .to_rfc3339_opts(SecondsFormat::Secs, false);
    let status = if input.delay_hours == 0 {
        "running"
    } else {
        "scheduled"
    };
    let job_id = Uuid::new_v4().to_string();
    let mut connection = generation::open_database(root)?;
    let transaction = connection
        .transaction()
        .map_err(|e| AppError::new("database", e.to_string()))?;
    transaction
        .execute(
            "INSERT INTO batch_jobs
             (job_id, job_type, name, document, status, scheduled_at, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            params![
                job_id,
                input.job_type,
                input.name.trim(),
                input.document,
                status,
                scheduled_at,
                stamp
            ],
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    for (index, item) in input.items.iter().enumerate() {
        let (provider, resolution) = if input.job_type == "generation" {
            let source = item
                .source_task_id
                .as_ref()
                .map(|task_id| {
                    transaction
                        .query_row(
                            "SELECT p.profile_id, p.base_url
                               FROM generations AS g JOIN generation_providers AS p
                                 ON p.task_id = g.task_id
                              WHERE g.task_id = ?1 AND g.document = ?2 AND g.shot_id = ?3
                                AND g.local_file <> ''",
                            params![task_id, input.document, item.shot_id],
                            |row| generation::read_binding(row, 0),
                        )
                        .optional()
                        .map_err(|error| AppError::new("database", error.to_string()))?
                        .flatten()
                        .ok_or_else(|| AppError::new("config", "当前视频没有可用的提交 API 记录"))
                })
                .transpose()?;
            let for_shot = |error: AppError| {
                AppError::new(&error.code, format!("{}：{}", item.shot_id, error.message))
            };
            let settings = settings_for(source.as_ref()).map_err(for_shot)?;
            validate_generation_item(item, &settings)?;
            let resolution =
                generation::resolve_resolution(&item.resolution, &settings.resolutions)
                    .map_err(for_shot)?;
            (Some(settings.binding()), resolution)
        } else {
            (None, item.resolution.clone())
        };
        transaction
            .execute(
                "INSERT INTO batch_job_items
                 (item_id, job_id, shot_id, shot_title, status, prompt, duration, resolution,
                  seed, image_refs, audio_refs, sort_order, created_at, updated_at, profile_id, submit_url, task_mode)
                 VALUES (?1, ?2, ?3, ?4, 'pending', ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12, ?13, ?14, ?15)",
                params![
                    Uuid::new_v4().to_string(),
                    job_id,
                    item.shot_id,
                    item.shot_title,
                    item.prompt,
                    item.duration,
                    resolution,
                    item.seed,
                    serde_json::to_string(&item.image_refs).unwrap_or_default(),
                    serde_json::to_string(&item.audio_refs).unwrap_or_default(),
                    index as i64,
                    stamp,
                    provider.as_ref().map(|binding| &binding.profile_id),
                    provider.as_ref().map(|binding| &binding.submit_url),
                    item.task_mode,
                ],
            )
            .map_err(|e| AppError::new("database", e.to_string()))?;
    }
    transaction
        .commit()
        .map_err(|e| AppError::new("database", e.to_string()))?;
    load_job(&generation::open_database(root)?, &job_id)
}

pub fn merge_episode(root: &Path, input: MergeEpisodeInput) -> Result<BatchJob> {
    if input.items.is_empty() {
        return Err(AppError::new("input", "请至少选择一个分镜"));
    }
    if input.name.trim().is_empty() {
        return Err(AppError::new("input", "任务名称不能为空"));
    }
    if input.document.trim().is_empty() {
        return Err(AppError::new("input", "缺少文档路径"));
    }
    for item in &input.items {
        if item.shot_id.trim().is_empty() {
            return Err(AppError::new("input", "分镜编号不能为空"));
        }
        if item.local_file.trim().is_empty() {
            return Err(AppError::new(
                "input",
                format!("{} 没有当前视频，无法合并", item.shot_id),
            ));
        }
    }
    let stamp = now();
    let job_id = Uuid::new_v4().to_string();
    let mut connection = generation::open_database(root)?;
    let transaction = connection
        .transaction()
        .map_err(|e| AppError::new("database", e.to_string()))?;
    if has_active_merge(&transaction, &input.document)? {
        return Err(AppError::new(
            "busy",
            "当前集已有合并任务进行中，请到任务列表查看",
        ));
    }
    transaction
        .execute(
            "INSERT INTO batch_jobs
             (job_id, job_type, name, document, status, scheduled_at, created_at, updated_at)
             VALUES (?1, 'merge', ?2, ?3, 'running', ?4, ?4, ?4)",
            params![job_id, input.name.trim(), input.document, stamp],
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    for (index, item) in input.items.iter().enumerate() {
        transaction
            .execute(
                "INSERT INTO batch_job_items
                 (item_id, job_id, shot_id, shot_title, status, prompt, duration, resolution,
                  seed, image_refs, audio_refs, local_file, sort_order, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 'pending', '', ?5, ?6, NULL, '[]', '[]', ?7, ?8, ?9, ?9)",
                params![
                    Uuid::new_v4().to_string(),
                    job_id,
                    item.shot_id,
                    item.shot_title,
                    item.duration.max(1),
                    item.resolution,
                    item.local_file,
                    index as i64,
                    stamp,
                ],
            )
            .map_err(|e| AppError::new("database", e.to_string()))?;
    }
    transaction
        .commit()
        .map_err(|e| AppError::new("database", e.to_string()))?;
    let job = load_job(&connection, &job_id)?;
    drop(connection);

    let root_buf = root.to_path_buf();
    let document = input.document.clone();
    let references: Vec<String> = input
        .items
        .iter()
        .map(|item| item.local_file.clone())
        .collect();
    let worker_id = job_id.clone();
    if let Err(error) = thread::Builder::new()
        .name("drama-craft-merge".into())
        .spawn(move || run_merge_job(&root_buf, &worker_id, &document, &references))
    {
        let _ = finish_merge_job(
            root,
            &job_id,
            Err(AppError::new(
                "ffmpeg",
                format!("无法启动合并任务：{error}"),
            )),
        );
        return Err(AppError::new(
            "ffmpeg",
            format!("无法启动合并任务：{error}"),
        ));
    }
    Ok(job)
}

fn normalize_document(value: &str) -> String {
    value.replace('\\', "/")
}

fn has_active_merge(connection: &rusqlite::Connection, document: &str) -> Result<bool> {
    let mut statement = connection
        .prepare(
            "SELECT document FROM batch_jobs
              WHERE job_type = 'merge' AND status IN ('scheduled', 'running')",
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    let documents = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| AppError::new("database", e.to_string()))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| AppError::new("database", e.to_string()))?;
    let needle = normalize_document(document);
    Ok(documents
        .iter()
        .any(|value| normalize_document(value) == needle))
}

fn run_merge_job(root: &Path, job_id: &str, document: &str, references: &[String]) {
    let claimed = (|| -> Result<usize> {
        let connection = generation::open_database(root)?;
        let stamp = now();
        connection
            .execute(
                "UPDATE batch_job_items
                    SET status = 'running', updated_at = ?2
                  WHERE job_id = ?1 AND status = 'pending'",
                params![job_id, stamp],
            )
            .map_err(|e| AppError::new("database", e.to_string()))
            .map(|changed| changed as usize)
    })();
    match claimed {
        Ok(0) | Err(_) => return,
        Ok(_) => {}
    }
    let outcome = crate::ffmpeg::concat_videos(root, document, references);
    let _ = finish_merge_job(root, job_id, outcome);
}

fn finish_merge_job(root: &Path, job_id: &str, outcome: Result<String>) -> Result<()> {
    let mut connection = generation::open_database(root)?;
    let transaction = connection
        .transaction()
        .map_err(|e| AppError::new("database", e.to_string()))?;
    let status: String = transaction
        .query_row(
            "SELECT status FROM batch_jobs WHERE job_id = ?1",
            [job_id],
            |row| row.get(0),
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    if status != "running" {
        return Ok(());
    }
    let updated = now();
    match outcome {
        Ok(filename) => {
            transaction
                .execute(
                    "UPDATE batch_jobs
                        SET status = 'completed', result_file = ?2, updated_at = ?3
                      WHERE job_id = ?1 AND status = 'running'",
                    params![job_id, filename, updated],
                )
                .map_err(|e| AppError::new("database", e.to_string()))?;
            transaction
                .execute(
                    "UPDATE batch_job_items
                        SET status = 'completed', updated_at = ?2
                      WHERE job_id = ?1 AND status = 'running'",
                    params![job_id, updated],
                )
                .map_err(|e| AppError::new("database", e.to_string()))?;
        }
        Err(error) => {
            transaction
                .execute(
                    "UPDATE batch_jobs
                        SET status = 'failed', updated_at = ?2
                      WHERE job_id = ?1 AND status = 'running'",
                    params![job_id, updated],
                )
                .map_err(|e| AppError::new("database", e.to_string()))?;
            transaction
                .execute(
                    "UPDATE batch_job_items
                        SET status = 'failed', error = ?2, updated_at = ?3
                      WHERE job_id = ?1 AND status IN ('pending', 'running')",
                    params![job_id, error.message, updated],
                )
                .map_err(|e| AppError::new("database", e.to_string()))?;
        }
    }
    transaction
        .commit()
        .map_err(|e| AppError::new("database", e.to_string()))?;
    Ok(())
}

pub fn list_jobs(root: &Path) -> Result<Vec<BatchJob>> {
    if !root
        .join(".drama-craft")
        .join("generations.sqlite3")
        .exists()
    {
        return Ok(Vec::new());
    }
    let connection = generation::open_database(root)?;
    let mut statement = connection
        .prepare("SELECT job_id FROM batch_jobs ORDER BY created_at DESC LIMIT 200")
        .map_err(|e| AppError::new("database", e.to_string()))?;
    let ids = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| AppError::new("database", e.to_string()))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| AppError::new("database", e.to_string()))?;
    let mut jobs = Vec::with_capacity(ids.len());
    for id in ids {
        jobs.push(load_job(&connection, &id)?);
    }
    Ok(jobs)
}

pub fn get_job(root: &Path, job_id: &str) -> Result<BatchJob> {
    load_job(&generation::open_database(root)?, job_id)
}

pub fn mark_video_applied(root: &Path, item_id: &str, local_file: &str) -> Result<()> {
    let connection = generation::open_database(root)?;
    let changed = connection
        .execute(
            "UPDATE batch_job_items
                SET applied_at = ?3
              WHERE item_id = ?1 AND local_file = ?2
                AND status = 'completed' AND applied_at IS NULL
                AND job_id IN (
                  SELECT job_id FROM batch_jobs WHERE job_type = 'generation'
                )",
            params![item_id, local_file, now()],
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    if changed == 0 {
        return Err(AppError::new("conflict", "批量视频结果状态已变化"));
    }
    Ok(())
}

pub fn cancel_job(root: &Path, job_id: &str) -> Result<BatchJob> {
    let connection = generation::open_database(root)?;
    let stamp = now();
    let changed = connection
        .execute(
            "UPDATE batch_jobs SET status = 'cancelled', updated_at = ?2 WHERE job_id = ?1",
            params![job_id, stamp],
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    if changed == 0 {
        return Err(AppError::new("input", "任务不存在"));
    }
    connection
        .execute(
            "UPDATE batch_job_items
                SET status = 'cancelled', updated_at = ?2
              WHERE job_id = ?1
                AND status IN ('pending', 'scheduled')",
            params![job_id, stamp],
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    refresh_job_status(&connection, job_id)
}

pub fn cancel_item(root: &Path, item_id: &str) -> Result<BatchJob> {
    let connection = generation::open_database(root)?;
    let (job_id, status): (String, String) = connection
        .query_row(
            "SELECT job_id, status FROM batch_job_items WHERE item_id = ?1",
            [item_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|_| AppError::new("input", "任务明细不存在"))?;
    if !matches!(status.as_str(), "pending" | "scheduled") {
        return Err(AppError::new(
            "input",
            "仅可取消尚未提交到视频服务的分镜明细",
        ));
    }
    let stamp = now();
    connection
        .execute(
            "UPDATE batch_job_items SET status = 'cancelled', updated_at = ?2 WHERE item_id = ?1",
            params![item_id, stamp],
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    refresh_job_status(&connection, &job_id)
}

pub fn sync_jobs(root: &Path) -> Result<Vec<BatchJob>> {
    if !root
        .join(".drama-craft")
        .join("generations.sqlite3")
        .exists()
    {
        return Ok(Vec::new());
    }
    let connection = generation::open_database(root)?;
    let mut statement = connection
        .prepare(
            "SELECT job_id, job_type FROM batch_jobs
              WHERE job_type IN ('generation', 'audio')
                AND (
                  status IN ('scheduled', 'running')
                  OR EXISTS (
                    SELECT 1 FROM batch_job_items AS items
                     WHERE items.job_id = batch_jobs.job_id
                       AND items.status IN ('submitted', 'running')
                  )
                )
              ORDER BY created_at ASC",
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    let ids = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| AppError::new("database", e.to_string()))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| AppError::new("database", e.to_string()))?;
    for (id, job_type) in &ids {
        let items = load_items(&connection, id)?;
        for item in items {
            if job_type == "audio" {
                let _ = sync_item_from_audio(&connection, &item)?;
            } else {
                let _ = sync_item_from_generation(&connection, &item)?;
            }
        }
        refresh_job_status(&connection, id)?;
    }
    list_jobs(root)
}

pub async fn advance(
    root: &Path,
    settings_for: impl FnOnce(Option<&ProviderBinding>) -> Result<GenerationSettings>,
) -> Result<BatchAdvanceResult> {
    let _ = sync_jobs(root)?;

    struct PendingSubmit {
        job_id: String,
        item_id: String,
        input: GenerationInput,
        provider: Option<ProviderBinding>,
    }

    let pending_submit = {
        let connection = generation::open_database(root)?;
        let mut statement = connection
            .prepare(
                "SELECT job_id, status, scheduled_at FROM batch_jobs
                  WHERE status IN ('scheduled', 'running') AND job_type = 'generation'
                  ORDER BY scheduled_at ASC, created_at ASC",
            )
            .map_err(|e| AppError::new("database", e.to_string()))?;
        let candidates = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(|e| AppError::new("database", e.to_string()))?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| AppError::new("database", e.to_string()))?;
        drop(statement);

        let stamp = now();
        let current = Local::now();
        let wait_for_result = has_in_flight_generation(&connection)?;
        let mut chosen: Option<PendingSubmit> = None;
        for (job_id, status, scheduled_at) in candidates {
            if parse_time(&scheduled_at)? > current {
                continue;
            }
            if status == "scheduled" {
                connection
                    .execute(
                        "UPDATE batch_jobs SET status = 'running', updated_at = ?2 WHERE job_id = ?1",
                        params![job_id, stamp],
                    )
                    .map_err(|e| AppError::new("database", e.to_string()))?;
            }
            if wait_for_result {
                refresh_job_status(&connection, &job_id)?;
                continue;
            }
            let pending = connection
                .query_row(
                    &format!(
                        "{ITEM_SELECT}
                          WHERE job_id = ?1 AND status = 'pending'
                          ORDER BY sort_order ASC, created_at ASC
                          LIMIT 1"
                    ),
                    [&job_id],
                    item_row,
                )
                .optional()
                .map_err(|e| AppError::new("database", e.to_string()))?;
            if let Some(item) = pending {
                let document: String = connection
                    .query_row(
                        "SELECT document FROM batch_jobs WHERE job_id = ?1",
                        [&job_id],
                        |row| row.get(0),
                    )
                    .map_err(|e| AppError::new("database", e.to_string()))?;
                chosen = Some(PendingSubmit {
                    job_id,
                    item_id: item.item_id.clone(),
                    provider: item.provider,
                    input: GenerationInput {
                        document,
                        shot_id: item.shot_id,
                        prompt: item.prompt,
                        duration: item.duration,
                        resolution: item.resolution,
                        seed: item.seed,
                        image_refs: item.image_refs,
                        audio_refs: item.audio_refs,
                        task_mode: item.task_mode,
                    },
                });
                break;
            }
            refresh_job_status(&connection, &job_id)?;
        }
        chosen
    };

    let submitted = if let Some(target) = pending_submit {
        let still_pending = {
            let connection = generation::open_database(root)?;
            connection
                .query_row(
                    "SELECT status FROM batch_job_items WHERE item_id = ?1",
                    [&target.item_id],
                    |row| row.get::<_, String>(0),
                )
                .map(|status| status == "pending")
                .unwrap_or(false)
        };
        if !still_pending {
            None
        } else {
            let result = match settings_for(target.provider.as_ref()) {
                Ok(settings) => generation::submit(root, &settings, target.input).await,
                Err(error) => Err(error),
            };
            match result {
                Ok(record) => {
                    let connection = generation::open_database(root)?;
                    let mapped = if record.local_file.is_some() {
                        "completed"
                    } else {
                        match record.status.to_ascii_lowercase().as_str() {
                            "failed" | "error" | "unknown" => "failed",
                            "cancelled" | "canceled" => "cancelled",
                            "download_failed" => "download_failed",
                            _ => "submitted",
                        }
                    };
                    let updated = now();
                    connection
                        .execute(
                            "UPDATE batch_job_items
                                SET status = ?2, generation_task_id = ?3, local_file = ?4,
                                    error = ?5, submitted_at = ?6, updated_at = ?6
                              WHERE item_id = ?1 AND status = 'pending'",
                            params![
                                target.item_id,
                                mapped,
                                record.task_id,
                                record.local_file,
                                record.error,
                                updated,
                            ],
                        )
                        .map_err(|e| AppError::new("database", e.to_string()))?;
                    refresh_job_status(&connection, &target.job_id)?;
                    load_items(&connection, &target.job_id)?
                        .into_iter()
                        .find(|row| row.item_id == target.item_id)
                }
                Err(error) => {
                    let connection = generation::open_database(root)?;
                    let updated = now();
                    connection
                        .execute(
                            "UPDATE batch_job_items
                                SET status = 'failed', error = ?2, updated_at = ?3
                              WHERE item_id = ?1 AND status = 'pending'",
                            params![target.item_id, error.message, updated],
                        )
                        .map_err(|e| AppError::new("database", e.to_string()))?;
                    refresh_job_status(&connection, &target.job_id)?;
                    load_items(&connection, &target.job_id)?
                        .into_iter()
                        .find(|row| row.item_id == target.item_id)
                }
            }
        }
    } else {
        None
    };

    Ok(BatchAdvanceResult {
        submitted,
        jobs: list_jobs(root)?,
    })
}

fn has_in_flight_audio(connection: &rusqlite::Connection) -> Result<bool> {
    let count: i64 = connection
        .query_row(
            "SELECT COUNT(*)
               FROM batch_job_items AS items
              JOIN batch_jobs AS jobs ON jobs.job_id = items.job_id
              WHERE jobs.job_type = 'audio'
                AND jobs.status IN ('scheduled', 'running')
                AND items.status IN ('submitted', 'running')",
            [],
            |row| row.get(0),
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    Ok(count > 0)
}

pub async fn advance_audio(root: &Path, settings: &AudioSettings) -> Result<BatchAdvanceResult> {
    let _ = sync_jobs(root)?;
    let target = {
        let connection = generation::open_database(root)?;
        if has_in_flight_audio(&connection)? {
            None
        } else {
            let mut statement = connection.prepare(
                "SELECT job_id, status, scheduled_at, document FROM batch_jobs WHERE status IN ('scheduled', 'running') AND job_type = 'audio' ORDER BY scheduled_at ASC, created_at ASC"
            ).map_err(|e| AppError::new("database", e.to_string()))?;
            let jobs = statement
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                    ))
                })
                .map_err(|e| AppError::new("database", e.to_string()))?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(|e| AppError::new("database", e.to_string()))?;
            drop(statement);
            let mut selected = None;
            for (job_id, status, scheduled_at, document) in jobs {
                if parse_time(&scheduled_at)? > Local::now() {
                    continue;
                }
                if status == "scheduled" {
                    connection.execute("UPDATE batch_jobs SET status = 'running', updated_at = ?2 WHERE job_id = ?1", params![job_id, now()]).map_err(|e| AppError::new("database", e.to_string()))?;
                }
                let pending = connection.query_row(
                    &format!("{ITEM_SELECT} WHERE job_id = ?1 AND status = 'pending' ORDER BY sort_order ASC, created_at ASC LIMIT 1"),
                    [&job_id], item_row,
                ).optional().map_err(|e| AppError::new("database", e.to_string()))?;
                if let Some(item) = pending {
                    selected = Some((
                        job_id,
                        item.clone(),
                        AudioInput {
                            document,
                            character_id: item.shot_id,
                            character_name: item.shot_title,
                            text: item.prompt,
                            voice_ref: item.audio_refs.first().cloned().unwrap_or_default(),
                            options: if item.resolution.trim().is_empty() {
                                audio::AudioOptions::default()
                            } else {
                                serde_json::from_str(&item.resolution)
                                    .map_err(|_| AppError::new("input", "音频任务参数快照无效"))?
                            },
                        },
                    ));
                    break;
                }
                refresh_job_status(&connection, &job_id)?;
            }
            selected
        }
    };
    let submitted = if let Some((job_id, item, input)) = target {
        match audio::submit(root, settings, input).await {
            Ok(record) => {
                let connection = generation::open_database(root)?;
                let mapped = if record.local_file.is_some() {
                    "completed"
                } else if matches!(
                    record.status.to_ascii_lowercase().as_str(),
                    "failed" | "error" | "cancelled" | "download_failed"
                ) {
                    record.status.as_str()
                } else {
                    "submitted"
                };
                let submitted_at = now();
                connection.execute("UPDATE batch_job_items SET status = ?2, generation_task_id = ?3, local_file = ?4, error = ?5, submitted_at = ?6, updated_at = ?6 WHERE item_id = ?1 AND status = 'pending'", params![item.item_id, mapped, record.task_id, record.local_file, record.error, submitted_at]).map_err(|e| AppError::new("database", e.to_string()))?;
                refresh_job_status(&connection, &job_id)?;
                load_items(&connection, &job_id)?
                    .into_iter()
                    .find(|row| row.item_id == item.item_id)
            }
            Err(error) => {
                let connection = generation::open_database(root)?;
                connection.execute("UPDATE batch_job_items SET status = 'failed', error = ?2, updated_at = ?3 WHERE item_id = ?1 AND status = 'pending'", params![item.item_id, error.message, now()]).map_err(|e| AppError::new("database", e.to_string()))?;
                refresh_job_status(&connection, &job_id)?;
                load_items(&connection, &job_id)?
                    .into_iter()
                    .find(|row| row.item_id == item.item_id)
            }
        }
    } else {
        None
    };
    Ok(BatchAdvanceResult {
        submitted,
        jobs: list_jobs(root)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn create_job(root: &Path, input: CreateBatchJobInput) -> Result<BatchJob> {
        super::create_job(root, input, |_| Ok(dummy_settings()))
    }

    #[test]
    fn completed_legacy_batch_items_are_not_replayed_and_new_items_are_marked_once() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let metadata = root.join(".drama-craft");
        fs::create_dir_all(&metadata).unwrap();
        let old = rusqlite::Connection::open(metadata.join("generations.sqlite3")).unwrap();
        old.execute_batch(
            "CREATE TABLE batch_jobs (
               job_id TEXT PRIMARY KEY, job_type TEXT NOT NULL, name TEXT NOT NULL,
               document TEXT NOT NULL, status TEXT NOT NULL, scheduled_at TEXT NOT NULL,
               created_at TEXT NOT NULL, updated_at TEXT NOT NULL
             );
             CREATE TABLE batch_job_items (
               item_id TEXT PRIMARY KEY, job_id TEXT NOT NULL, shot_id TEXT NOT NULL,
               shot_title TEXT NOT NULL, status TEXT NOT NULL, prompt TEXT NOT NULL,
               duration INTEGER NOT NULL, resolution TEXT NOT NULL, seed INTEGER,
               image_refs TEXT NOT NULL, audio_refs TEXT NOT NULL,
               generation_task_id TEXT, submitted_at TEXT, local_file TEXT, error TEXT,
               sort_order INTEGER NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL
             );
             INSERT INTO batch_jobs VALUES
               ('old-job','generation','旧任务','01.md','completed','2026-01-01',
                '2026-01-01','2026-01-02');
             INSERT INTO batch_job_items VALUES
               ('old-item','old-job','S001','第一镜','completed','提示词',5,'480p',NULL,
                '[]','[]',NULL,NULL,'old.mp4',NULL,0,'2026-01-01','2026-01-02');",
        )
        .unwrap();
        drop(old);

        let migrated = get_job(root, "old-job").unwrap();
        assert_eq!(migrated.items[0].applied_at.as_deref(), Some("2026-01-02"));
        assert!(mark_video_applied(root, "old-item", "old.mp4").is_err());

        let new_job = create_job(
            root,
            CreateBatchJobInput {
                job_type: "generation".into(),
                name: "新任务".into(),
                document: "01.md".into(),
                delay_hours: 0,
                items: vec![sample_item("S001")],
                ..Default::default()
            },
        )
        .unwrap();
        let item_id = &new_job.items[0].item_id;
        let connection = generation::open_database(root).unwrap();
        connection
            .execute(
                "UPDATE batch_job_items SET status = 'completed', local_file = 'new.mp4'
                  WHERE item_id = ?1",
                [item_id],
            )
            .unwrap();
        drop(connection);
        assert!(get_job(root, &new_job.job_id).unwrap().items[0]
            .applied_at
            .is_none());
        assert!(mark_video_applied(root, item_id, "wrong.mp4").is_err());
        mark_video_applied(root, item_id, "new.mp4").unwrap();
        assert!(get_job(root, &new_job.job_id).unwrap().items[0]
            .applied_at
            .is_some());
        assert!(mark_video_applied(root, item_id, "new.mp4").is_err());
    }

    fn sample_item(shot: &str) -> BatchJobItemInput {
        BatchJobItemInput {
            shot_id: shot.into(),
            shot_title: format!("{shot} 标题"),
            prompt: "测试提示词".into(),
            duration: 5,
            resolution: "768p竖(768*1376)".into(),
            seed: None,
            image_refs: vec!["frame.png".into()],
            audio_refs: vec![],
            source_task_id: None,
            task_mode: None,
        }
    }

    #[test]
    fn create_cancel_job_and_item() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let job = create_job(
            root,
            CreateBatchJobInput {
                job_type: "generation".into(),
                name: "本集批量生成".into(),
                document: "01.md".into(),
                delay_hours: 2,
                items: vec![sample_item("S001"), sample_item("S002")],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(job.status, "scheduled");
        assert_eq!(job.item_total, 2);
        assert_eq!(job.items.len(), 2);
        assert!(job.items.iter().all(|item| item.status == "pending"));

        let after_item = cancel_item(root, &job.items[0].item_id).unwrap();
        assert_eq!(after_item.items[0].status, "cancelled");
        assert_eq!(after_item.items[1].status, "pending");
        assert_eq!(after_item.status, "scheduled");

        let cancelled = cancel_job(root, &job.job_id).unwrap();
        assert_eq!(cancelled.status, "cancelled");
        assert!(cancelled
            .items
            .iter()
            .all(|item| item.status == "cancelled"));
    }

    #[test]
    fn rejects_empty_batch() {
        let dir = tempdir().unwrap();
        let error = create_job(
            dir.path(),
            CreateBatchJobInput {
                job_type: "generation".into(),
                name: "空任务".into(),
                document: "01.md".into(),
                delay_hours: 0,
                items: vec![],
                ..Default::default()
            },
        )
        .unwrap_err();
        assert_eq!(error.code, "input");
    }

    #[test]
    fn rejects_video_batch_without_an_explicit_resolution() {
        let dir = tempdir().unwrap();
        let mut item = sample_item("S001");
        item.resolution.clear();
        let error = create_job(
            dir.path(),
            CreateBatchJobInput {
                job_type: "generation".into(),
                name: "未选择分辨率".into(),
                document: "01.md".into(),
                delay_hours: 0,
                items: vec![item],
                ..Default::default()
            },
        )
        .unwrap_err();
        assert_eq!(error.code, "input");
        assert!(error.message.contains("分辨率"));
    }

    #[test]
    fn creates_audio_job_without_video_fields() {
        let dir = tempdir().unwrap();
        let job = create_job(
            dir.path(),
            CreateBatchJobInput {
                job_type: "audio".into(),
                name: "本集批量音频".into(),
                document: "01.md".into(),
                delay_hours: 0,
                items: vec![BatchJobItemInput {
                    shot_id: "C01".into(),
                    shot_title: "秦墨".into(),
                    prompt: "这是角色台词。".into(),
                    duration: 1,
                    resolution: String::new(),
                    seed: None,
                    image_refs: vec![],
                    audio_refs: vec!["01 音色_秦墨.wav".into()],
                    source_task_id: None,
                    task_mode: None,
                }],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(job.job_type, "audio");
        assert_eq!(job.items[0].shot_title, "秦墨");
        assert_eq!(job.items[0].audio_refs, vec!["01 音色_秦墨.wav"]);
    }

    #[test]
    fn cancelled_audio_job_does_not_leave_an_in_flight_blocker() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let job = create_job(
            root,
            CreateBatchJobInput {
                job_type: "audio".into(),
                name: "本集批量音频".into(),
                document: "01.md".into(),
                delay_hours: 0,
                items: vec![BatchJobItemInput {
                    shot_id: "C01".into(),
                    shot_title: "秦墨".into(),
                    prompt: "这是角色台词。".into(),
                    duration: 1,
                    resolution: String::new(),
                    seed: None,
                    image_refs: vec![],
                    audio_refs: vec!["01 音色_秦墨.wav".into()],
                    source_task_id: None,
                    task_mode: None,
                }],
                ..Default::default()
            },
        )
        .unwrap();
        set_item_status(root, "C01", "running");

        let cancelled = cancel_job(root, &job.job_id).unwrap();
        assert_eq!(cancelled.status, "cancelled");
        assert_eq!(cancelled.items[0].status, "running");
        assert!(!has_in_flight_audio(&generation::open_database(root).unwrap()).unwrap());
    }

    #[test]
    fn sync_finishes_remote_item_after_parent_job_was_cancelled() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let job = create_job(
            root,
            CreateBatchJobInput {
                job_type: "audio".into(),
                name: "本集批量音频".into(),
                document: "01.md".into(),
                delay_hours: 0,
                items: vec![BatchJobItemInput {
                    shot_id: "C01".into(),
                    shot_title: "秦墨".into(),
                    prompt: "这是角色台词。".into(),
                    duration: 1,
                    resolution: String::new(),
                    seed: None,
                    image_refs: vec![],
                    audio_refs: vec!["01 音色_秦墨.wav".into()],
                    source_task_id: None,
                    task_mode: None,
                }],
                ..Default::default()
            },
        )
        .unwrap();
        audio::task_provider(root, "missing").unwrap();
        let connection = generation::open_database(root).unwrap();
        connection
            .execute(
                "UPDATE batch_job_items
                    SET status = 'running', generation_task_id = 'audio-finished'
                  WHERE item_id = ?1",
                [&job.items[0].item_id],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO audio_generations
                    (task_id, document, character_id, character_name, status,
                     local_file, profile_id, submit_url, created_at, updated_at)
                 VALUES
                    ('audio-finished', '01.md', 'C01', '秦墨', 'SUCCESS',
                     '0001_秦墨.wav', 'fixture', 'https://example.test/submit', ?1, ?1)",
                [now()],
            )
            .unwrap();
        drop(connection);
        cancel_job(root, &job.job_id).unwrap();

        sync_jobs(root).unwrap();

        let synced = get_job(root, &job.job_id).unwrap();
        assert_eq!(synced.status, "cancelled");
        assert_eq!(synced.items[0].status, "completed");
        assert_eq!(synced.items[0].local_file.as_deref(), Some("0001_秦墨.wav"));
    }

    fn two_shot_job(root: &std::path::Path) -> BatchJob {
        create_job(
            root,
            CreateBatchJobInput {
                job_type: "generation".into(),
                name: "本集批量生成".into(),
                document: "01.md".into(),
                delay_hours: 0,
                items: vec![sample_item("S001"), sample_item("S002")],
                ..Default::default()
            },
        )
        .unwrap()
    }

    fn set_item_status(root: &std::path::Path, shot_id: &str, status: &str) {
        let connection = generation::open_database(root).unwrap();
        connection
            .execute(
                "UPDATE batch_job_items SET status = ?2 WHERE shot_id = ?1",
                params![shot_id, status],
            )
            .unwrap();
    }

    fn dummy_settings() -> GenerationSettings {
        GenerationSettings {
            profile_id: "fixture".into(),
            platform_type: "autodl".into(),
            submit_url: "http://127.0.0.1:1/submit".into(),
            query_url: "http://127.0.0.1:1/result/{task_id}".into(),
            resolutions: vec!["768p竖(768*1376)".into()],
            model: String::new(),
            audio: true,
            watermark: false,
            authorization: String::new(),
            ..Default::default()
        }
    }

    #[test]
    fn advance_does_not_submit_next_while_previous_in_flight() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let job = two_shot_job(root);
        set_item_status(root, "S001", "submitted");
        let advanced = tauri::async_runtime::block_on(advance(root, |_| {
            panic!("must not resolve settings while a previous task is in flight")
        }))
        .unwrap();
        assert!(advanced.submitted.is_none());
        let items = get_job(root, &job.job_id).unwrap().items;
        assert_eq!(items[0].status, "submitted");
        assert_eq!(items[1].status, "pending");
    }

    #[test]
    fn advances_mixed_batch_using_current_video_api_and_current_settings_for_new_shots() {
        use std::{
            io::{Read, Write},
            net::{TcpListener, TcpStream},
        };

        fn read_request(stream: &mut TcpStream) -> String {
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

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut submit, _) = listener.accept().unwrap();
            let submitted = read_request(&mut submit);
            assert!(submitted.starts_with("POST /historical "));
            assert!(submitted.contains("768p"));
            assert!(submitted.contains("测试提示词"));
            let body = br#"{"code":"Success","data":{"task_id":"task-2","status":"queued"}}"#;
            write!(
                submit,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            submit.write_all(body).unwrap();
        });

        let dir = tempdir().unwrap();
        let root = crate::storage::canonical_directory(dir.path()).unwrap();
        crate::storage::create_document(&root, "01.md", "# S001\n").unwrap();
        fs::write(root.join("frame.png"), b"synthetic-image").unwrap();
        let previous = GenerationSettings {
            profile_id: "historical".into(),
            platform_type: "autodl".into(),
            submit_url: format!("http://{address}/historical"),
            query_url: format!("http://{address}/result/{{task_id}}"),
            resolutions: vec!["768p竖(768*1376)".into()],
            model: String::new(),
            audio: true,
            watermark: false,
            authorization: String::new(),
            ..Default::default()
        };
        let initial_active = dummy_settings();
        let connection = generation::open_database(&root).unwrap();
        for (task_id, profile) in [("selected", &previous), ("newer", &initial_active)] {
            connection
                .execute(
                    "INSERT INTO generations
                     (task_id, document, shot_id, status, prompt, duration, resolution,
                      image_refs, audio_refs, local_file, created_at, updated_at)
                     VALUES (?1, '01.md', 'S002', 'completed', '旧提示词', 4,
                             '480p竖', '[]', '[]', ?2, ?1, ?1)",
                    params![task_id, format!("{task_id}.mp4")],
                )
                .unwrap();
            connection
                .execute(
                    "INSERT INTO generation_providers (task_id, profile_id, base_url) VALUES (?1, ?2, ?3)",
                    params![task_id, profile.profile_id, profile.submit_url],
                )
                .unwrap();
        }
        drop(connection);
        let mut repeat = sample_item("S002");
        repeat.source_task_id = Some("selected".into());
        repeat.resolution = "768p竖".into();
        let job = super::create_job(
            &root,
            CreateBatchJobInput {
                job_type: "generation".into(),
                name: "本集批量生成".into(),
                document: "01.md".into(),
                delay_hours: 0,
                items: vec![sample_item("S001"), repeat],
                ..Default::default()
            },
            |source| match source {
                None => Ok(initial_active.clone()),
                Some(binding) => {
                    assert_eq!(*binding, previous.binding());
                    Ok(previous.clone())
                }
            },
        )
        .unwrap();
        assert_eq!(job.items[0].provider, Some(initial_active.binding()));
        assert_eq!(job.items[1].provider, Some(previous.binding()));
        assert_eq!(job.items[1].resolution, "768p竖(768*1376)");
        let failed = tauri::async_runtime::block_on(advance(&root, |binding| {
            assert_eq!(binding, Some(&initial_active.binding()));
            Err(AppError::new("config", "原 API 不可用"))
        }))
        .unwrap();
        assert_eq!(failed.submitted.unwrap().status, "failed");
        let advanced = tauri::async_runtime::block_on(advance(&root, |binding| {
            assert_eq!(binding, Some(&previous.binding()));
            Ok(previous.clone())
        }))
        .unwrap();
        assert_eq!(
            advanced
                .submitted
                .as_ref()
                .map(|item| item.shot_id.as_str()),
            Some("S002")
        );
        let items = get_job(&root, &job.job_id).unwrap().items;
        assert_eq!(items[0].status, "failed");
        assert_eq!(items[1].status, "submitted");
        assert_eq!(items[1].generation_task_id.as_deref(), Some("task-2"));
        let records = generation::history(&root, "01.md", "S002").unwrap();
        let submitted = records
            .iter()
            .find(|record| record.task_id == "task-2")
            .unwrap();
        assert_eq!(submitted.prompt, "测试提示词");
        assert_eq!(submitted.provider, Some(previous.binding()));
        server.join().unwrap();
    }

    #[test]
    fn merge_episode_writes_result_and_task_record() {
        let dir = tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        fs::write(root.join("01.md"), "# 一集\n").unwrap();
        let first = root.join("S001.mp4");
        let second = root.join("S002.mp4");
        if !crate::ffmpeg::write_test_clip(&first, 1) || !crate::ffmpeg::write_test_clip(&second, 1)
        {
            panic!("未找到打包的 FFmpeg，请先运行 npm run ffmpeg:download");
        }
        let job = merge_episode(
            &root,
            MergeEpisodeInput {
                document: "01.md".into(),
                name: "合并任务 · 01.md · 2".into(),
                items: vec![
                    MergeShotInput {
                        shot_id: "S001".into(),
                        shot_title: "一".into(),
                        local_file: "S001.mp4".into(),
                        duration: 5,
                        resolution: "480p横".into(),
                    },
                    MergeShotInput {
                        shot_id: "S002".into(),
                        shot_title: "二".into(),
                        local_file: "S002.mp4".into(),
                        duration: 5,
                        resolution: "480p横".into(),
                    },
                ],
            },
        )
        .unwrap();
        assert_eq!(job.job_type, "merge");
        assert_eq!(job.status, "running");
        assert!(job.result_file.is_none());
        let job = wait_merge_job(&root, &job.job_id);
        assert_eq!(job.status, "completed");
        assert_eq!(job.item_completed, 2);
        let filename = job.result_file.expect("result");
        assert!(filename.starts_with("0001 merge_"));
        assert!(root.join(&filename).is_file());
        assert_eq!(job.items[0].local_file.as_deref(), Some("S001.mp4"));
        assert_eq!(fs::read_to_string(root.join("01.md")).unwrap(), "# 一集\n");
    }

    #[test]
    fn rejects_second_merge_while_episode_busy() {
        let dir = tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        fs::write(root.join("01.md"), "# 一集\n").unwrap();
        let clip = root.join("S001.mp4");
        if !crate::ffmpeg::write_test_clip(&clip, 1) {
            panic!("未找到打包的 FFmpeg，请先运行 npm run ffmpeg:download");
        }
        let connection = generation::open_database(&root).unwrap();
        let stamp = now();
        connection
            .execute(
                "INSERT INTO batch_jobs
                 (job_id, job_type, name, document, status, scheduled_at, created_at, updated_at)
                 VALUES ('job-busy', 'merge', '占用', '01.md', 'running', ?1, ?1, ?1)",
                params![stamp],
            )
            .unwrap();
        drop(connection);
        let error = merge_episode(
            &root,
            MergeEpisodeInput {
                document: "01.md".into(),
                name: "第二次".into(),
                items: vec![MergeShotInput {
                    shot_id: "S001".into(),
                    shot_title: "一".into(),
                    local_file: "S001.mp4".into(),
                    duration: 5,
                    resolution: "480p横".into(),
                }],
            },
        )
        .unwrap_err();
        assert_eq!(error.code, "busy");
    }

    #[test]
    fn creates_and_validates_qianwen_happywan_batch_items() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let hw_settings = GenerationSettings {
            profile_id: "hw-profile".into(),
            platform_type: "qianwen".into(),
            submit_url: "http://127.0.0.1:1/video-synthesis".into(),
            query_url: "http://127.0.0.1:1/tasks/{task_id}".into(),
            resolutions: vec!["720P横(16:9)".into(), "1080P竖(9:16)".into()],
            model: "happywan".into(),
            audio: true,
            watermark: false,
            authorization: "sk-ws-test".into(),
            ..Default::default()
        };
        let mut long_shot = sample_item("S001");
        long_shot.duration = 25;
        long_shot.resolution = "720p横".into();
        long_shot.task_mode = Some("reference".into());
        let mut auto_shot = sample_item("S002");
        auto_shot.duration = -1;
        auto_shot.resolution = "1080P竖(9:16)".into();
        auto_shot.task_mode = Some("first_frame".into());

        let job = super::create_job(
            root,
            CreateBatchJobInput {
                job_type: "generation".into(),
                name: "HappyWan 批量".into(),
                document: "01.md".into(),
                delay_hours: 0,
                items: vec![long_shot.clone(), auto_shot],
                ..Default::default()
            },
            |_| Ok(hw_settings.clone()),
        )
        .unwrap();
        assert_eq!(job.items.len(), 2);
        assert_eq!(job.items[0].duration, 25);
        assert_eq!(job.items[0].resolution, "720P横(16:9)");
        assert_eq!(job.items[0].task_mode.as_deref(), Some("reference"));
        assert_eq!(job.items[1].duration, -1);
        assert_eq!(job.items[1].task_mode.as_deref(), Some("first_frame"));

        // Reject >15s for AutoDL
        assert!(super::create_job(
            root,
            CreateBatchJobInput {
                job_type: "generation".into(),
                name: "AutoDL 超时长".into(),
                document: "01.md".into(),
                delay_hours: 0,
                items: vec![long_shot],
                ..Default::default()
            },
            |_| Ok(dummy_settings()),
        )
        .is_err());

        // Reject duration 1s or 46s for HappyWan
        let mut bad_dur = sample_item("S003");
        bad_dur.duration = 1;
        bad_dur.resolution = "720P横(16:9)".into();
        assert!(super::create_job(
            root,
            CreateBatchJobInput {
                job_type: "generation".into(),
                name: "HappyWan 无效时长".into(),
                document: "01.md".into(),
                delay_hours: 0,
                items: vec![bad_dur],
                ..Default::default()
            },
            |_| Ok(hw_settings.clone()),
        )
        .is_err());

        // Xiaoyunque batch validation (MiniMax-H3 + Seedance 2.0 1080p guard)
        let xyq_h3_settings = GenerationSettings {
            profile_id: "xyq-h3".into(),
            provider_id: "p-xyq".into(),
            platform_type: "xiaoyunque".into(),
            submit_url: "http://127.0.0.1:1/submit_run".into(),
            query_url: "http://127.0.0.1:1/query".into(),
            upload_url: "http://127.0.0.1:1/upload".into(),
            resolutions: vec!["720p横(16:9)".into(), "1080p横(16:9)".into()],
            model: "MiniMax-H3".into(),
            authorization: "xyq-ak".into(),
            ..Default::default()
        };
        let mut xyq_ok = sample_item("S010");
        xyq_ok.resolution = "720p横(16:9)".into();
        let xyq_job = super::create_job(
            root,
            CreateBatchJobInput {
                job_type: "generation".into(),
                name: "小云雀 H3".into(),
                document: "01.md".into(),
                delay_hours: 0,
                items: vec![xyq_ok],
                ..Default::default()
            },
            |_| Ok(xyq_h3_settings.clone()),
        )
        .unwrap();
        assert_eq!(xyq_job.items[0].resolution, "720p横(16:9)");

        let mut xyq_bad_1080 = sample_item("S011");
        xyq_bad_1080.resolution = "1080p横(16:9)".into();
        assert!(super::create_job(
            root,
            CreateBatchJobInput {
                job_type: "generation".into(),
                name: "小云雀 1080p 校验".into(),
                document: "01.md".into(),
                delay_hours: 0,
                items: vec![xyq_bad_1080],
                ..Default::default()
            },
            |_| Ok(xyq_h3_settings.clone()),
        )
        .is_err());

        // Qianwen wan3.0-video enforces 30s cap
        let wan3_settings = GenerationSettings {
            model: "wan3.0-video".into(),
            ..hw_settings
        };
        let mut wan3_too_long = sample_item("S012");
        wan3_too_long.duration = 35;
        wan3_too_long.resolution = "720P横(16:9)".into();
        assert!(super::create_job(
            root,
            CreateBatchJobInput {
                job_type: "generation".into(),
                name: "Wan3 超时长".into(),
                document: "01.md".into(),
                delay_hours: 0,
                items: vec![wan3_too_long],
                ..Default::default()
            },
            |_| Ok(wan3_settings.clone()),
        )
        .is_err());
    }

    fn wait_merge_job(root: &std::path::Path, job_id: &str) -> BatchJob {
        for _ in 0..400 {
            let job = get_job(root, job_id).unwrap();
            if !matches!(job.status.as_str(), "running" | "scheduled") {
                return job;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("merge job did not finish");
    }
}

use crate::storage::{AppError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

pub const DATABASE_NAME: &str = "generations.sqlite3";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderJobRecord {
    pub task_id: String,
    pub document: String,
    pub shot_id: String,
    pub tier: String,
    pub backend: String,
    pub engine: String,
    pub resolution: String,
    pub fps: u32,
    pub samples: u32,
    pub frame_start: u32,
    pub frame_end: u32,
    pub scene_file: String,
    pub script_file: Option<String>,
    pub job_spec_json: String,
    pub status: String,
    pub progress_frame: u32,
    pub progress_total: u32,
    pub elapsed_ms: Option<u64>,
    pub blender_version: Option<String>,
    pub remote_url: Option<String>,
    pub local_file: Option<String>,
    pub log_file: Option<String>,
    pub error: Option<String>,
    pub provider_id: Option<String>,
    pub profile_id: Option<String>,
    pub submit_url: Option<String>,
    pub created_at: String,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsJobRecord {
    pub task_id: String,
    pub document: String,
    pub shot_id: String,
    pub line_id: String,
    pub character_id: String,
    pub speaker: String,
    pub text: String,
    pub text_hash: String,
    pub provider_id: Option<String>,
    pub profile_id: Option<String>,
    pub platform: Option<String>,
    pub model: Option<String>,
    pub voice_ref: String,
    pub submit_url: Option<String>,
    pub status: String,
    pub remote_url: Option<String>,
    pub local_file: Option<String>,
    pub duration_sec: Option<f64>,
    pub lip_sync_file: Option<String>,
    pub elapsed_ms: Option<u64>,
    pub error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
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
            | "download_failed"
            | "exported"
            | "imported"
    )
}

pub fn open_database(root: &Path) -> Result<Connection> {
    let dir = root.join(".drama-craft");
    fs::create_dir_all(&dir)?;
    let connection = Connection::open(dir.join(DATABASE_NAME))
        .map_err(|e| AppError::new("database", e.to_string()))?;
    connection
        .execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA busy_timeout=5000;
             CREATE TABLE IF NOT EXISTS render_jobs (
               task_id TEXT PRIMARY KEY,
               document TEXT NOT NULL,
               shot_id TEXT NOT NULL,
               tier TEXT NOT NULL,
               backend TEXT NOT NULL,
               engine TEXT NOT NULL,
               resolution TEXT NOT NULL,
               fps INTEGER NOT NULL,
               samples INTEGER NOT NULL,
               frame_start INTEGER NOT NULL,
               frame_end INTEGER NOT NULL,
               scene_file TEXT NOT NULL,
               script_file TEXT,
               job_spec_json TEXT NOT NULL,
               status TEXT NOT NULL,
               progress_frame INTEGER NOT NULL DEFAULT 0,
               progress_total INTEGER NOT NULL DEFAULT 0,
               elapsed_ms INTEGER,
               blender_version TEXT,
               remote_url TEXT,
               local_file TEXT,
               log_file TEXT,
               error TEXT,
               provider_id TEXT,
               profile_id TEXT,
               submit_url TEXT,
               created_at TEXT NOT NULL,
               started_at TEXT,
               finished_at TEXT,
               updated_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS render_jobs_shot_idx
               ON render_jobs(document, shot_id, created_at DESC);
             CREATE INDEX IF NOT EXISTS render_jobs_created_idx
               ON render_jobs(created_at DESC);

             CREATE TABLE IF NOT EXISTS tts_jobs (
               task_id TEXT PRIMARY KEY,
               document TEXT NOT NULL,
               shot_id TEXT NOT NULL,
               line_id TEXT NOT NULL,
               character_id TEXT NOT NULL,
               speaker TEXT NOT NULL,
               text TEXT NOT NULL,
               text_hash TEXT NOT NULL,
               provider_id TEXT,
               profile_id TEXT,
               platform TEXT,
               model TEXT,
               voice_ref TEXT NOT NULL,
               submit_url TEXT,
               status TEXT NOT NULL,
               remote_url TEXT,
               local_file TEXT,
               duration_sec REAL,
               lip_sync_file TEXT,
               elapsed_ms INTEGER,
               error TEXT,
               created_at TEXT NOT NULL,
               updated_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS tts_jobs_shot_idx
               ON tts_jobs(document, shot_id, line_id, created_at DESC);
             CREATE INDEX IF NOT EXISTS tts_jobs_hash_idx
               ON tts_jobs(document, text_hash, status);",
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    Ok(connection)
}

fn database_exists(root: &Path) -> bool {
    root.join(".drama-craft").join(DATABASE_NAME).exists()
}

fn map_render_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<RenderJobRecord> {
    Ok(RenderJobRecord {
        task_id: row.get(0)?,
        document: row.get(1)?,
        shot_id: row.get(2)?,
        tier: row.get(3)?,
        backend: row.get(4)?,
        engine: row.get(5)?,
        resolution: row.get(6)?,
        fps: row.get::<_, i64>(7)?.max(1) as u32,
        samples: row.get::<_, i64>(8)?.max(0) as u32,
        frame_start: row.get::<_, i64>(9)?.max(0) as u32,
        frame_end: row.get::<_, i64>(10)?.max(0) as u32,
        scene_file: row.get(11)?,
        script_file: row.get(12)?,
        job_spec_json: row.get(13)?,
        status: row.get(14)?,
        progress_frame: row.get::<_, i64>(15)?.max(0) as u32,
        progress_total: row.get::<_, i64>(16)?.max(0) as u32,
        elapsed_ms: row.get::<_, Option<i64>>(17)?.map(|v| v.max(0) as u64),
        blender_version: row.get(18)?,
        remote_url: row.get(19)?,
        local_file: row.get(20)?,
        log_file: row.get(21)?,
        error: row.get(22)?,
        provider_id: row.get(23)?,
        profile_id: row.get(24)?,
        submit_url: row.get(25)?,
        created_at: row.get(26)?,
        started_at: row.get(27)?,
        finished_at: row.get(28)?,
        updated_at: row.get(29)?,
    })
}

const RENDER_SELECT: &str = "SELECT
  task_id, document, shot_id, tier, backend, engine, resolution, fps, samples,
  frame_start, frame_end, scene_file, script_file, job_spec_json, status,
  progress_frame, progress_total, elapsed_ms, blender_version, remote_url,
  local_file, log_file, error, provider_id, profile_id, submit_url,
  created_at, started_at, finished_at, updated_at
  FROM render_jobs";

pub fn insert_render_job(root: &Path, rec: &RenderJobRecord) -> Result<()> {
    open_database(root)?
        .execute(
            "INSERT OR REPLACE INTO render_jobs (
               task_id, document, shot_id, tier, backend, engine, resolution, fps, samples,
               frame_start, frame_end, scene_file, script_file, job_spec_json, status,
               progress_frame, progress_total, elapsed_ms, blender_version, remote_url,
               local_file, log_file, error, provider_id, profile_id, submit_url,
               created_at, started_at, finished_at, updated_at
             ) VALUES (
               ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9,
               ?10, ?11, ?12, ?13, ?14, ?15,
               ?16, ?17, ?18, ?19, ?20,
               ?21, ?22, ?23, ?24, ?25, ?26,
               ?27, ?28, ?29, ?30
             )",
            params![
                rec.task_id,
                rec.document,
                rec.shot_id,
                rec.tier,
                rec.backend,
                rec.engine,
                rec.resolution,
                rec.fps as i64,
                rec.samples as i64,
                rec.frame_start as i64,
                rec.frame_end as i64,
                rec.scene_file,
                rec.script_file,
                rec.job_spec_json,
                rec.status,
                rec.progress_frame as i64,
                rec.progress_total as i64,
                rec.elapsed_ms.map(|v| v as i64),
                rec.blender_version,
                rec.remote_url,
                rec.local_file,
                rec.log_file,
                rec.error,
                rec.provider_id,
                rec.profile_id,
                rec.submit_url,
                rec.created_at,
                rec.started_at,
                rec.finished_at,
                rec.updated_at,
            ],
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    Ok(())
}

pub fn get_render_job(root: &Path, task_id: &str) -> Result<RenderJobRecord> {
    open_database(root)?
        .query_row(
            &format!("{RENDER_SELECT} WHERE task_id = ?1"),
            [task_id],
            map_render_row,
        )
        .map_err(|e| AppError::new("database", format!("未找到渲染任务 {task_id}：{e}")))
}

pub fn list_render_jobs_by_document(root: &Path, document: &str) -> Result<Vec<RenderJobRecord>> {
    if !database_exists(root) {
        return Ok(Vec::new());
    }
    let conn = open_database(root)?;
    let mut stmt = conn
        .prepare(&format!(
            "{RENDER_SELECT} WHERE document = ?1 ORDER BY created_at DESC"
        ))
        .map_err(|e| AppError::new("database", e.to_string()))?;
    let rows = stmt
        .query_map([document], map_render_row)
        .map_err(|e| AppError::new("database", e.to_string()))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| AppError::new("database", e.to_string()))?;
    Ok(rows)
}

pub fn list_render_history(
    root: &Path,
    document: &str,
    shot_id: &str,
) -> Result<Vec<RenderJobRecord>> {
    if !database_exists(root) {
        return Ok(Vec::new());
    }
    let conn = open_database(root)?;
    let mut stmt = conn
        .prepare(&format!(
            "{RENDER_SELECT} WHERE document = ?1 AND shot_id = ?2 ORDER BY created_at DESC LIMIT 50"
        ))
        .map_err(|e| AppError::new("database", e.to_string()))?;
    let rows = stmt
        .query_map(params![document, shot_id], map_render_row)
        .map_err(|e| AppError::new("database", e.to_string()))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| AppError::new("database", e.to_string()))?;
    Ok(rows)
}

pub fn list_all_render_jobs(root: &Path, limit: usize) -> Result<Vec<RenderJobRecord>> {
    if !database_exists(root) {
        return Ok(Vec::new());
    }
    let conn = open_database(root)?;
    let mut stmt = conn
        .prepare(&format!(
            "{RENDER_SELECT} ORDER BY created_at DESC LIMIT ?1"
        ))
        .map_err(|e| AppError::new("database", e.to_string()))?;
    let rows = stmt
        .query_map([limit.clamp(1, 1000) as i64], map_render_row)
        .map_err(|e| AppError::new("database", e.to_string()))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| AppError::new("database", e.to_string()))?;
    Ok(rows)
}

pub fn update_render_progress(
    root: &Path,
    task_id: &str,
    status: &str,
    progress_frame: u32,
    progress_total: u32,
    updated_at: &str,
) -> Result<()> {
    open_database(root)?
        .execute(
            "UPDATE render_jobs
                SET status = ?2, progress_frame = ?3, progress_total = ?4, updated_at = ?5
              WHERE task_id = ?1",
            params![
                task_id,
                status,
                progress_frame as i64,
                progress_total as i64,
                updated_at
            ],
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    Ok(())
}

pub fn delete_render_job(
    root: &Path,
    document: &str,
    shot_id: &str,
    task_id: &str,
) -> Result<RenderJobRecord> {
    let rec = get_render_job(root, task_id)?;
    if rec.document != document || rec.shot_id != shot_id {
        return Err(AppError::new("render", "渲染记录不属于当前分镜"));
    }
    if !is_terminal_status(&rec.status) {
        return Err(AppError::new("render", "进行中的渲染任务不能删除"));
    }
    open_database(root)?
        .execute("DELETE FROM render_jobs WHERE task_id = ?1", [task_id])
        .map_err(|e| AppError::new("database", e.to_string()))?;
    Ok(rec)
}

fn map_tts_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<TtsJobRecord> {
    Ok(TtsJobRecord {
        task_id: row.get(0)?,
        document: row.get(1)?,
        shot_id: row.get(2)?,
        line_id: row.get(3)?,
        character_id: row.get(4)?,
        speaker: row.get(5)?,
        text: row.get(6)?,
        text_hash: row.get(7)?,
        provider_id: row.get(8)?,
        profile_id: row.get(9)?,
        platform: row.get(10)?,
        model: row.get(11)?,
        voice_ref: row.get(12)?,
        submit_url: row.get(13)?,
        status: row.get(14)?,
        remote_url: row.get(15)?,
        local_file: row.get(16)?,
        duration_sec: row.get(17)?,
        lip_sync_file: row.get(18)?,
        elapsed_ms: row.get::<_, Option<i64>>(19)?.map(|v| v.max(0) as u64),
        error: row.get(20)?,
        created_at: row.get(21)?,
        updated_at: row.get(22)?,
    })
}

const TTS_SELECT: &str = "SELECT
  task_id, document, shot_id, line_id, character_id, speaker, text, text_hash,
  provider_id, profile_id, platform, model, voice_ref, submit_url, status,
  remote_url, local_file, duration_sec, lip_sync_file, elapsed_ms, error,
  created_at, updated_at
  FROM tts_jobs";

pub fn insert_tts_job(root: &Path, rec: &TtsJobRecord) -> Result<()> {
    open_database(root)?
        .execute(
            "INSERT OR REPLACE INTO tts_jobs (
               task_id, document, shot_id, line_id, character_id, speaker, text, text_hash,
               provider_id, profile_id, platform, model, voice_ref, submit_url, status,
               remote_url, local_file, duration_sec, lip_sync_file, elapsed_ms, error,
               created_at, updated_at
             ) VALUES (
               ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
               ?9, ?10, ?11, ?12, ?13, ?14, ?15,
               ?16, ?17, ?18, ?19, ?20, ?21,
               ?22, ?23
             )",
            params![
                rec.task_id,
                rec.document,
                rec.shot_id,
                rec.line_id,
                rec.character_id,
                rec.speaker,
                rec.text,
                rec.text_hash,
                rec.provider_id,
                rec.profile_id,
                rec.platform,
                rec.model,
                rec.voice_ref,
                rec.submit_url,
                rec.status,
                rec.remote_url,
                rec.local_file,
                rec.duration_sec,
                rec.lip_sync_file,
                rec.elapsed_ms.map(|v| v as i64),
                rec.error,
                rec.created_at,
                rec.updated_at,
            ],
        )
        .map_err(|e| AppError::new("database", e.to_string()))?;
    Ok(())
}

pub fn get_tts_job(root: &Path, task_id: &str) -> Result<TtsJobRecord> {
    open_database(root)?
        .query_row(
            &format!("{TTS_SELECT} WHERE task_id = ?1"),
            [task_id],
            map_tts_row,
        )
        .map_err(|e| AppError::new("database", format!("未找到 TTS 任务 {task_id}：{e}")))
}

pub fn find_cached_tts_job(
    root: &Path,
    document: &str,
    text_hash: &str,
) -> Result<Option<TtsJobRecord>> {
    if !database_exists(root) {
        return Ok(None);
    }
    open_database(root)?
        .query_row(
            &format!(
                "{TTS_SELECT}
                  WHERE document = ?1 AND text_hash = ?2
                    AND status = 'completed' AND local_file IS NOT NULL
                  ORDER BY updated_at DESC LIMIT 1"
            ),
            params![document, text_hash],
            map_tts_row,
        )
        .optional()
        .map_err(|e| AppError::new("database", e.to_string()))
}

pub fn list_tts_jobs_by_document(root: &Path, document: &str) -> Result<Vec<TtsJobRecord>> {
    if !database_exists(root) {
        return Ok(Vec::new());
    }
    let conn = open_database(root)?;
    let mut stmt = conn
        .prepare(&format!(
            "{TTS_SELECT} WHERE document = ?1 ORDER BY created_at DESC"
        ))
        .map_err(|e| AppError::new("database", e.to_string()))?;
    let rows = stmt
        .query_map([document], map_tts_row)
        .map_err(|e| AppError::new("database", e.to_string()))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| AppError::new("database", e.to_string()))?;
    Ok(rows)
}

pub fn list_all_tts_jobs(root: &Path, limit: usize) -> Result<Vec<TtsJobRecord>> {
    if !database_exists(root) {
        return Ok(Vec::new());
    }
    let conn = open_database(root)?;
    let mut stmt = conn
        .prepare(&format!("{TTS_SELECT} ORDER BY created_at DESC LIMIT ?1"))
        .map_err(|e| AppError::new("database", e.to_string()))?;
    let rows = stmt
        .query_map([limit.clamp(1, 1000) as i64], map_tts_row)
        .map_err(|e| AppError::new("database", e.to_string()))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| AppError::new("database", e.to_string()))?;
    Ok(rows)
}

pub fn delete_tts_job(root: &Path, task_id: &str) -> Result<TtsJobRecord> {
    let rec = get_tts_job(root, task_id)?;
    if !is_terminal_status(&rec.status) {
        return Err(AppError::new("tts", "进行中的 TTS 任务不能删除"));
    }
    open_database(root)?
        .execute("DELETE FROM tts_jobs WHERE task_id = ?1", [task_id])
        .map_err(|e| AppError::new("database", e.to_string()))?;
    Ok(rec)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn stores_and_queries_render_and_tts_jobs() {
        let dir = tempdir().unwrap();
        let rec = RenderJobRecord {
            task_id: "r-1".into(),
            document: "episodes/0001-test/剧本.md".into(),
            shot_id: "S0001".into(),
            tier: "preview".into(),
            backend: "local_workbench".into(),
            engine: "workbench".into(),
            resolution: "640x360".into(),
            fps: 24,
            samples: 8,
            frame_start: 1,
            frame_end: 48,
            scene_file: "公共素材/场景/王宫大殿.blend".into(),
            script_file: None,
            job_spec_json: "{}".into(),
            status: "running".into(),
            progress_frame: 0,
            progress_total: 48,
            elapsed_ms: None,
            blender_version: Some("3.6.18".into()),
            remote_url: None,
            local_file: None,
            log_file: None,
            error: None,
            provider_id: None,
            profile_id: None,
            submit_url: None,
            created_at: "2026-12-23T09:00:00+08:00".into(),
            started_at: Some("2026-12-23T09:00:01+08:00".into()),
            finished_at: None,
            updated_at: "2026-12-23T09:00:01+08:00".into(),
        };
        insert_render_job(dir.path(), &rec).unwrap();
        assert!(delete_render_job(dir.path(), &rec.document, "S0001", "r-1").is_err());
        update_render_progress(
            dir.path(),
            "r-1",
            "completed",
            48,
            48,
            "2026-12-23T09:00:05+08:00",
        )
        .unwrap();
        let list = list_render_history(dir.path(), &rec.document, "S0001").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].progress_frame, 48);
        assert_eq!(list[0].status, "completed");

        let tts = TtsJobRecord {
            task_id: "t-1".into(),
            document: rec.document.clone(),
            shot_id: "S0001".into(),
            line_id: "L01".into(),
            character_id: "CHAR_QINMO".into(),
            speaker: "秦墨".into(),
            text: "封绳已经断了。".into(),
            text_hash: "abc123".into(),
            provider_id: Some("p1".into()),
            profile_id: Some("r1".into()),
            platform: Some("autodl".into()),
            model: Some("indextts2-v1".into()),
            voice_ref: "公共素材/音色/秦墨.wav".into(),
            submit_url: Some("https://autodl.art/submit".into()),
            status: "completed".into(),
            remote_url: None,
            local_file: Some("配音/S0001_L01_abc123.wav".into()),
            duration_sec: Some(1.86),
            lip_sync_file: Some("配音/S0001_L01_abc123_lipsync.json".into()),
            elapsed_ms: Some(1200),
            error: None,
            created_at: "2026-12-23T09:00:00+08:00".into(),
            updated_at: "2026-12-23T09:00:01+08:00".into(),
        };
        insert_tts_job(dir.path(), &tts).unwrap();
        let cached = find_cached_tts_job(dir.path(), &rec.document, "abc123")
            .unwrap()
            .unwrap();
        assert_eq!(cached.duration_sec, Some(1.86));
    }
}

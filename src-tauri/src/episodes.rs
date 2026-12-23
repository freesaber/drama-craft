use crate::{
    assets,
    db::{self, RenderJobRecord, TtsJobRecord},
    storage::{self, AppError, Result, EPISODES_DIR},
};
use chrono::{Local, SecondsFormat};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
use walkdir::WalkDir;

pub const MANIFEST_SCHEMA_VERSION: u32 = 3;
pub const EPISODE_SCRIPT_FILE: &str = "剧本.md";
pub const EPISODE_MANIFEST_FILE: &str = "manifest.json";
pub const EPISODE_NOTES_FILE: &str = "制作说明.md";
pub const EPISODE_SUBDIRS: [&str; 6] = ["舞台", "配音", "音轨", "字幕", "脚本", "制作"];

fn default_schema_version() -> u32 {
    MANIFEST_SCHEMA_VERSION
}

fn default_episode_status() -> String {
    "draft".into()
}

fn default_shot_status() -> String {
    "pending".into()
}

fn default_review_status() -> String {
    "pending".into()
}

fn default_aspect_ratio() -> String {
    "16:9".into()
}

fn default_fps() -> u32 {
    24
}

fn default_preview_width() -> u32 {
    640
}

fn default_preview_height() -> u32 {
    360
}

fn default_final_width() -> u32 {
    1920
}

fn default_final_height() -> u32 {
    1080
}

fn default_lead_in() -> f64 {
    0.2
}

fn default_tail_out() -> f64 {
    0.35
}

fn default_pause_after() -> f64 {
    0.25
}

fn default_speed() -> f64 {
    1.0
}

fn default_true() -> bool {
    true
}

fn default_scale() -> [f64; 3] {
    [1.0, 1.0, 1.0]
}

fn default_lens_mm() -> f64 {
    50.0
}

fn default_duration_mode() -> String {
    "auto_tts".into()
}

fn default_line_status() -> String {
    "pending".into()
}

fn default_move_type() -> String {
    "static".into()
}

fn now_iso() -> String {
    Local::now().to_rfc3339_opts(SecondsFormat::Secs, false)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeDefaults {
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default = "default_aspect_ratio")]
    pub aspect_ratio: String,
    #[serde(default = "default_preview_width")]
    pub preview_width: u32,
    #[serde(default = "default_preview_height")]
    pub preview_height: u32,
    #[serde(default = "default_final_width")]
    pub final_width: u32,
    #[serde(default = "default_final_height")]
    pub final_height: u32,
    #[serde(default = "default_lead_in")]
    pub lead_in_sec: f64,
    #[serde(default = "default_tail_out")]
    pub tail_out_sec: f64,
}

impl Default for EpisodeDefaults {
    fn default() -> Self {
        Self {
            fps: default_fps(),
            aspect_ratio: default_aspect_ratio(),
            preview_width: default_preview_width(),
            preview_height: default_preview_height(),
            final_width: default_final_width(),
            final_height: default_final_height(),
            lead_in_sec: default_lead_in(),
            tail_out_sec: default_tail_out(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinalExport {
    pub version: u32,
    pub file: String,
    pub created_at: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CastMember {
    pub asset_id: String,
    #[serde(default)]
    pub slot: String,
    #[serde(default)]
    pub position: [f64; 3],
    #[serde(default)]
    pub rotation_deg: [f64; 3],
    #[serde(default = "default_scale")]
    pub scale: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attach_to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion_asset_id: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub expression: String,
    #[serde(default = "default_true")]
    pub visible: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CameraMove {
    /// `"static" | "dolly" | "pan" | "orbit"`
    #[serde(rename = "type", default = "default_move_type")]
    pub move_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_position: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_target: Option<[f64; 3]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CameraSpec {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub preset_name: String,
    #[serde(default)]
    pub position: [f64; 3],
    #[serde(default)]
    pub target: [f64; 3],
    #[serde(default = "default_lens_mm")]
    pub lens_mm: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub move_spec: Option<CameraMove>,
}

impl Default for CameraSpec {
    fn default() -> Self {
        Self {
            preset_name: String::new(),
            position: [0.0, -3.5, 1.55],
            target: [0.0, 0.0, 1.35],
            lens_mm: default_lens_mm(),
            move_spec: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DialogueLine {
    pub line_id: String,
    #[serde(default)]
    pub character_id: String,
    #[serde(default)]
    pub speaker: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_override: Option<String>,
    #[serde(default = "default_speed")]
    pub speed: f64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub emotion: String,
    #[serde(default = "default_pause_after")]
    pub pause_after_sec: f64,
    #[serde(default)]
    pub start_offset_sec: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_sec: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lip_sync_file: Option<String>,
    #[serde(default = "default_line_status")]
    pub tts_status: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotTiming {
    #[serde(default = "default_fps")]
    pub fps: u32,
    /// `"auto_tts"` or `"manual"`
    #[serde(default = "default_duration_mode")]
    pub duration_mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manual_duration_sec: Option<f64>,
    #[serde(default)]
    pub duration_sec: f64,
    #[serde(default)]
    pub frame_start: u32,
    #[serde(default)]
    pub frame_end: u32,
}

impl Default for ShotTiming {
    fn default() -> Self {
        Self {
            fps: default_fps(),
            duration_mode: default_duration_mode(),
            manual_duration_sec: None,
            duration_sec: 3.0,
            frame_start: 1,
            frame_end: 72,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotRenderState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assembled_blend: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_preview: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_final: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_video: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_elapsed_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotManifest {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default = "default_shot_status")]
    pub status: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub scene_asset_id: String,
    #[serde(default)]
    pub cast: Vec<CastMember>,
    #[serde(default)]
    pub camera: CameraSpec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_script: Option<String>,
    #[serde(default)]
    pub lines: Vec<DialogueLine>,
    #[serde(default)]
    pub timing: ShotTiming,
    #[serde(default)]
    pub render: ShotRenderState,
    #[serde(default = "default_review_status")]
    pub review_status: String,
    #[serde(default)]
    pub review_note: String,
}

impl Default for ShotManifest {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            status: default_shot_status(),
            summary: String::new(),
            scene_asset_id: String::new(),
            cast: Vec::new(),
            camera: CameraSpec::default(),
            custom_script: None,
            lines: Vec::new(),
            timing: ShotTiming::default(),
            render: ShotRenderState::default(),
            review_status: default_review_status(),
            review_note: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotPatch {
    pub title: Option<String>,
    pub status: Option<String>,
    pub summary: Option<String>,
    pub scene_asset_id: Option<String>,
    pub cast: Option<Vec<CastMember>>,
    pub camera: Option<CameraSpec>,
    pub custom_script: Option<String>,
    pub lines: Option<Vec<DialogueLine>>,
    pub timing: Option<ShotTiming>,
    pub render: Option<ShotRenderState>,
    pub selected_preview: Option<String>,
    pub selected_final: Option<String>,
    pub selected_video: Option<String>,
    pub assembled_blend: Option<String>,
    pub review_status: Option<String>,
    pub review_note: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeStageSpec {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub scene_summary: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub entry_html: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub featured_asset_ids: Vec<String>,
}

impl EpisodeStageSpec {
    pub fn is_empty(&self) -> bool {
        self.scene_summary.trim().is_empty()
            && self.entry_html.trim().is_empty()
            && self.featured_asset_ids.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeManifest {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub episode_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default = "default_episode_status")]
    pub status: String,
    #[serde(default)]
    pub defaults: EpisodeDefaults,
    #[serde(default, skip_serializing_if = "EpisodeStageSpec::is_empty")]
    pub stage: EpisodeStageSpec,
    #[serde(default)]
    pub finals: Vec<FinalExport>,
    #[serde(default)]
    pub shots: Vec<ShotManifest>,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeSummary {
    pub episode_id: String,
    pub dir_name: String,
    pub title: String,
    pub status: String,
    pub document_path: String,
    pub shot_count: usize,
    pub tts_ready_count: usize,
    pub line_count: usize,
    pub approved_shot_count: usize,
    pub selected_video_count: usize,
    pub final_count: usize,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderFile {
    pub name: String,
    pub relative_path: String,
    pub folder: String,
    pub kind: String,
    pub size: u64,
    pub modified_at: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeDetail {
    pub dir_name: String,
    pub document_path: String,
    pub manifest: EpisodeManifest,
    pub script_text: String,
    pub script_hash: String,
    pub has_notes: bool,
    pub stage_entry_path: String,
    pub stage_entry_exists: bool,
    pub files: BTreeMap<String, Vec<FolderFile>>,
    pub total_render_jobs: u32,
    pub total_tts_jobs: u32,
    pub shot_render_counts: BTreeMap<String, u32>,
}

pub fn normalize_episode_id(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::new("input", "请提供分集编号，例如 0001"));
    }
    if trimmed.chars().all(|c| c.is_ascii_digit()) {
        return Ok(format!("{trimmed:0>4}"));
    }
    storage::validate_name(trimmed)?;
    Ok(trimmed.to_owned())
}

pub fn validate_shot_id(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || trimmed
            .chars()
            .any(|c| c.is_control() || "/\\<>:\"|?*".contains(c))
    {
        return Err(AppError::new("input", "分镜编号无效"));
    }
    Ok(trimmed.to_owned())
}

/// Recompute sequential line start offsets and shot duration/frame range from real TTS durations.
pub fn recalculate_shot_timing(shot: &mut ShotManifest, defaults: &EpisodeDefaults) {
    let fps = if shot.timing.fps > 0 {
        shot.timing.fps
    } else {
        defaults.fps.max(1)
    };
    shot.timing.fps = fps;
    shot.timing.frame_start = 1;

    let mut cursor = defaults.lead_in_sec.max(0.0);
    let mut has_measured_audio = false;
    for line in &mut shot.lines {
        line.start_offset_sec = round3(cursor);
        let dur = line.duration_sec.filter(|d| d.is_finite() && *d > 0.0);
        if let Some(d) = dur {
            has_measured_audio = true;
            cursor += d + line.pause_after_sec.max(0.0);
        } else {
            // Rough placeholder estimate (~4 chars/sec) until real TTS audio is generated.
            let chars = line.text.chars().count().max(1) as f64;
            cursor += (chars / 4.0).max(0.8) + line.pause_after_sec.max(0.0);
        }
    }

    let total_sec = if shot.timing.duration_mode == "manual" {
        shot.timing
            .manual_duration_sec
            .filter(|d| d.is_finite() && *d > 0.0)
            .unwrap_or(shot.timing.duration_sec.max(0.5))
    } else if shot.lines.is_empty() {
        shot.timing
            .manual_duration_sec
            .filter(|d| d.is_finite() && *d > 0.0)
            .unwrap_or(3.0)
    } else {
        let _ = has_measured_audio;
        (cursor + defaults.tail_out_sec.max(0.0)).max(0.5)
    };

    shot.timing.duration_sec = round3(total_sec);
    shot.timing.frame_end = (total_sec * fps as f64).ceil().max(1.0) as u32;
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

pub fn resolve_episode_dir(root: &Path, selector: &str) -> Result<(String, PathBuf)> {
    let trimmed = selector.trim();
    if trimmed.is_empty() {
        return Err(AppError::new("input", "请指定分集编号或目录名"));
    }
    let episodes_root = root.join(EPISODES_DIR);
    if !episodes_root.is_dir() {
        return Err(AppError::new("episode", format!("未找到分集：{trimmed}")));
    }
    let normalized_id = trimmed
        .chars()
        .all(|c| c.is_ascii_digit())
        .then(|| format!("{trimmed:0>4}"));
    let mut entries = Vec::new();
    for item in fs::read_dir(&episodes_root)? {
        let item = item?;
        if item.file_type()?.is_symlink() || !item.file_type()?.is_dir() {
            continue;
        }
        let dir_name = item.file_name().to_string_lossy().into_owned();
        if dir_name.starts_with('.') {
            continue;
        }
        entries.push((dir_name, item.path()));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    if let Some((name, path)) = entries.iter().find(|(n, _)| n == trimmed) {
        return Ok((name.clone(), path.clone()));
    }
    let prefix = normalized_id.as_deref().unwrap_or(trimmed);
    for (name, path) in &entries {
        if name == prefix
            || name.starts_with(&format!("{prefix}-"))
            || name.starts_with(&format!("{prefix} "))
        {
            return Ok((name.clone(), path.clone()));
        }
        let manifest_path = path.join(EPISODE_MANIFEST_FILE);
        if let Ok(bytes) = fs::read(manifest_path) {
            if let Ok(manifest) = serde_json::from_slice::<EpisodeManifest>(&bytes) {
                if manifest.episode_id == prefix || manifest.episode_id == trimmed {
                    return Ok((name.clone(), path.clone()));
                }
            }
        }
    }
    Err(AppError::new("episode", format!("未找到分集：{trimmed}")))
}

pub fn document_rel_path(dir_name: &str) -> String {
    format!("{EPISODES_DIR}/{dir_name}/{EPISODE_SCRIPT_FILE}")
}

fn manifest_rel_path(dir_name: &str) -> String {
    format!("{EPISODES_DIR}/{dir_name}/{EPISODE_MANIFEST_FILE}")
}

pub fn episode_selector_from_document(document: &str) -> Option<&str> {
    let rest = document.strip_prefix(&format!("{EPISODES_DIR}/"))?;
    rest.split_once('/').map(|(dir, _)| dir)
}

pub fn init_episode(root: &Path, raw_id: &str, title: &str) -> Result<EpisodeDetail> {
    let episode_id = normalize_episode_id(raw_id)?;
    let clean_title = title.trim();
    if clean_title.is_empty() {
        return Err(AppError::new("input", "请填写分集标题"));
    }
    let dir_name = format!("{episode_id}-{clean_title}");
    storage::validate_name(&dir_name)?;
    let episodes_root = root.join(EPISODES_DIR);
    fs::create_dir_all(&episodes_root)?;
    if resolve_episode_dir(root, &episode_id).is_ok() {
        return Err(AppError::new(
            "episode",
            format!("分集 {episode_id} 已存在，请勿重复创建"),
        ));
    }
    let dir = episodes_root.join(&dir_name);
    fs::create_dir(&dir)?;
    for sub in EPISODE_SUBDIRS {
        fs::create_dir_all(dir.join(sub))?;
    }
    let defaults = storage::load_project(root)
        .ok()
        .and_then(|(m, _)| m.defaults)
        .map(|d| EpisodeDefaults {
            fps: d.fps,
            aspect_ratio: d.aspect_ratio,
            preview_width: d.preview_width,
            preview_height: d.preview_height,
            final_width: d.final_width,
            final_height: d.final_height,
            ..EpisodeDefaults::default()
        })
        .unwrap_or_default();
    let script_content = format!(
        "# 第{episode_id}集 {clean_title}\n\n## 本集概要\n\n> 在此概述本集剧情目标、冲突与出场资产。\n\n## S0001 示例镜头\n\n- **场景资产**：待绑定\n- **出场角色/道具**：待绑定\n- **机位/运镜**：待设定\n- **对白**：待填写\n"
    );
    storage::atomic_write(
        &dir.join(EPISODE_SCRIPT_FILE),
        script_content.as_bytes(),
        true,
    )?;
    let manifest = EpisodeManifest {
        schema_version: MANIFEST_SCHEMA_VERSION,
        episode_id,
        title: clean_title.to_owned(),
        status: default_episode_status(),
        defaults,
        stage: EpisodeStageSpec {
            entry_html: "舞台/index.html".into(),
            ..Default::default()
        },
        finals: Vec::new(),
        shots: Vec::new(),
        updated_at: now_iso(),
    };
    storage::atomic_write(
        &dir.join(EPISODE_MANIFEST_FILE),
        &serde_json::to_vec_pretty(&manifest)?,
        true,
    )?;
    load_episode(root, &dir_name)
}

pub fn read_manifest(root: &Path, selector: &str) -> Result<(String, EpisodeManifest)> {
    let (dir_name, dir) = resolve_episode_dir(root, selector)?;
    let path = dir.join(EPISODE_MANIFEST_FILE);
    if !path.is_file() {
        return Err(AppError::new(
            "episode",
            format!("分集 {dir_name} 缺少 {EPISODE_MANIFEST_FILE}"),
        ));
    }
    let mut manifest: EpisodeManifest = serde_json::from_slice(&fs::read(path)?)?;
    manifest.schema_version = MANIFEST_SCHEMA_VERSION;
    Ok((dir_name, manifest))
}

pub fn write_manifest(
    root: &Path,
    selector: &str,
    mut manifest: EpisodeManifest,
) -> Result<(String, EpisodeManifest)> {
    let (dir_name, dir) = resolve_episode_dir(root, selector)?;
    manifest.schema_version = MANIFEST_SCHEMA_VERSION;
    manifest.updated_at = now_iso();
    for shot in &mut manifest.shots {
        shot.id = validate_shot_id(&shot.id)?;
        if shot.status.trim().is_empty() {
            shot.status = default_shot_status();
        }
        if shot.review_status.trim().is_empty() {
            shot.review_status = default_review_status();
        }
        recalculate_shot_timing(shot, &manifest.defaults);
    }
    let path = storage::safe_relative_path(root, &manifest_rel_path(&dir_name), false, false)?;
    debug_assert_eq!(path, dir.join(EPISODE_MANIFEST_FILE));
    storage::atomic_write(&path, &serde_json::to_vec_pretty(&manifest)?, false)?;
    Ok((dir_name, manifest))
}

fn opt_string_field(value: String) -> Option<String> {
    let trimmed = value.trim().to_owned();
    (!trimmed.is_empty()).then_some(trimmed)
}

pub fn apply_shot_patch(shot: &mut ShotManifest, patch: ShotPatch) {
    if let Some(v) = patch.title {
        shot.title = v.trim().to_owned();
    }
    if let Some(v) = patch.status {
        if !v.trim().is_empty() {
            shot.status = v.trim().to_owned();
        }
    }
    if let Some(v) = patch.summary {
        shot.summary = v;
    }
    if let Some(v) = patch.scene_asset_id {
        shot.scene_asset_id = v.trim().to_owned();
    }
    if let Some(v) = patch.cast {
        shot.cast = v;
    }
    if let Some(v) = patch.camera {
        shot.camera = v;
    }
    if let Some(v) = patch.custom_script {
        shot.custom_script = opt_string_field(v);
    }
    if let Some(v) = patch.lines {
        shot.lines = v;
    }
    if let Some(v) = patch.timing {
        shot.timing = v;
    }
    if let Some(v) = patch.render {
        shot.render = v;
    }
    if let Some(v) = patch.selected_preview {
        shot.render.selected_preview = opt_string_field(v);
    }
    if let Some(v) = patch.selected_final {
        shot.render.selected_final = opt_string_field(v);
    }
    if let Some(v) = patch.selected_video {
        shot.render.selected_video = opt_string_field(v);
    }
    if let Some(v) = patch.assembled_blend {
        shot.render.assembled_blend = opt_string_field(v);
    }
    if let Some(v) = patch.review_status {
        if !v.trim().is_empty() {
            shot.review_status = v.trim().to_owned();
        }
    }
    if let Some(v) = patch.review_note {
        shot.review_note = v;
    }
}

pub fn upsert_shot(
    root: &Path,
    selector: &str,
    shot_id: &str,
    patch: ShotPatch,
) -> Result<EpisodeManifest> {
    let shot_id = validate_shot_id(shot_id)?;
    let (dir_name, mut manifest) = read_manifest(root, selector)?;
    if let Some(existing) = manifest.shots.iter_mut().find(|s| s.id == shot_id) {
        apply_shot_patch(existing, patch);
    } else {
        let mut created = ShotManifest {
            id: shot_id,
            timing: ShotTiming {
                fps: manifest.defaults.fps,
                ..Default::default()
            },
            ..Default::default()
        };
        apply_shot_patch(&mut created, patch);
        manifest.shots.push(created);
    }
    Ok(write_manifest(root, &dir_name, manifest)?.1)
}

pub fn delete_shot(root: &Path, selector: &str, shot_id: &str) -> Result<EpisodeManifest> {
    let (dir_name, mut manifest) = read_manifest(root, selector)?;
    manifest.shots.retain(|s| s.id != shot_id);
    Ok(write_manifest(root, &dir_name, manifest)?.1)
}

pub fn sync_render_to_manifest(
    root: &Path,
    selector: &str,
    record: &RenderJobRecord,
) -> Result<Option<EpisodeManifest>> {
    let (dir_name, mut manifest) = read_manifest(root, selector)?;
    let Some(shot) = manifest.shots.iter_mut().find(|s| s.id == record.shot_id) else {
        return Ok(None);
    };
    let mut changed = false;
    if let Some(elapsed) = record.elapsed_ms {
        shot.render.last_elapsed_ms = Some(elapsed);
        changed = true;
    }
    if let Some(local_file) = record.local_file.as_deref().filter(|s| !s.is_empty()) {
        if record.tier == "assemble" {
            shot.render.assembled_blend = Some(local_file.to_owned());
            if shot.status == "pending" {
                shot.status = "assembled".into();
            }
            changed = true;
        } else if record.tier == "bundle" {
            if shot.status == "pending" || shot.status == "assembled" {
                shot.status = "bundled".into();
            }
            changed = true;
        } else if record.tier == "final" {
            shot.render.selected_final = Some(local_file.to_owned());
            shot.render.selected_video = Some(local_file.to_owned());
            shot.status = "final_ready".into();
            changed = true;
        } else {
            shot.render.selected_preview = Some(local_file.to_owned());
            if shot.render.selected_video.is_none() || shot.status != "final_ready" {
                shot.render.selected_video = Some(local_file.to_owned());
            }
            shot.status = "preview_ready".into();
            changed = true;
        }
    } else if matches!(record.status.as_str(), "failed" | "error") {
        shot.status = "failed".into();
        changed = true;
    }
    if !changed {
        return Ok(None);
    }
    Ok(Some(write_manifest(root, &dir_name, manifest)?.1))
}

pub fn record_final_export(
    root: &Path,
    selector: &str,
    version: u32,
    file: &str,
    note: &str,
) -> Result<EpisodeManifest> {
    let (dir_name, mut manifest) = read_manifest(root, selector)?;
    manifest.finals.retain(|f| f.file != file);
    manifest.finals.push(FinalExport {
        version,
        file: file.to_owned(),
        created_at: now_iso(),
        note: note.trim().to_owned(),
    });
    manifest.finals.sort_by_key(|f| f.version);
    manifest.status = "merged".into();
    Ok(write_manifest(root, &dir_name, manifest)?.1)
}

pub fn next_final_version(manifest: &EpisodeManifest, episode_dir: &Path) -> u32 {
    let mut max_v = manifest.finals.iter().map(|f| f.version).max().unwrap_or(0);
    if let Ok(entries) = fs::read_dir(episode_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(rest) = name
                .strip_prefix("成片_v")
                .and_then(|s| s.strip_suffix(".mp4"))
            {
                if let Ok(v) = rest.parse::<u32>() {
                    max_v = max_v.max(v);
                }
            }
        }
    }
    max_v + 1
}

pub fn list_episodes(root: &Path) -> Result<Vec<EpisodeSummary>> {
    let episodes_root = root.join(EPISODES_DIR);
    if !episodes_root.is_dir() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for entry in fs::read_dir(&episodes_root)? {
        let entry = entry?;
        if entry.file_type()?.is_symlink() || !entry.file_type()?.is_dir() {
            continue;
        }
        let dir_name = entry.file_name().to_string_lossy().into_owned();
        if dir_name.starts_with('.') {
            continue;
        }
        let manifest_path = entry.path().join(EPISODE_MANIFEST_FILE);
        if !manifest_path.is_file() {
            continue;
        }
        let Ok(bytes) = fs::read(&manifest_path) else {
            continue;
        };
        let Ok(manifest) = serde_json::from_slice::<EpisodeManifest>(&bytes) else {
            continue;
        };
        let approved_shot_count = manifest
            .shots
            .iter()
            .filter(|s| s.review_status == "approved")
            .count();
        let selected_video_count = manifest
            .shots
            .iter()
            .filter(|s| {
                s.render
                    .selected_video
                    .as_deref()
                    .is_some_and(|v| !v.is_empty())
            })
            .count();
        let line_count: usize = manifest.shots.iter().map(|s| s.lines.len()).sum();
        let tts_ready_count: usize = manifest
            .shots
            .iter()
            .flat_map(|s| s.lines.iter())
            .filter(|l| l.audio_file.as_deref().is_some_and(|a| !a.is_empty()))
            .count();
        items.push(EpisodeSummary {
            episode_id: manifest.episode_id,
            title: manifest.title,
            status: manifest.status,
            document_path: document_rel_path(&dir_name),
            shot_count: manifest.shots.len(),
            tts_ready_count,
            line_count,
            approved_shot_count,
            selected_video_count,
            final_count: manifest.finals.len(),
            updated_at: manifest.updated_at,
            dir_name,
        });
    }
    items.sort_by(|a, b| a.dir_name.cmp(&b.dir_name));
    Ok(items)
}

fn modified_iso(path: &Path) -> String {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .map(|t| chrono::DateTime::<Local>::from(t).to_rfc3339_opts(SecondsFormat::Secs, false))
        .unwrap_or_default()
}

pub fn load_episode(root: &Path, selector: &str) -> Result<EpisodeDetail> {
    let (dir_name, manifest) = read_manifest(root, selector)?;
    let dir = root.join(EPISODES_DIR).join(&dir_name);
    let doc_rel = document_rel_path(&dir_name);
    let script_path = dir.join(EPISODE_SCRIPT_FILE);
    let (script_text, script_hash) = if script_path.is_file() {
        let snap = storage::read_document(root, &doc_rel)?;
        (snap.text, snap.hash)
    } else {
        (String::new(), String::new())
    };
    let has_notes = dir.join(EPISODE_NOTES_FILE).is_file();
    let stage_entry_path = {
        let raw = manifest.stage.entry_html.trim().replace('\\', "/");
        if raw.is_empty() || Path::new(&raw).is_absolute() || raw.split('/').any(|s| s == "..") {
            "舞台/index.html".to_owned()
        } else {
            raw
        }
    };
    let stage_entry_exists = dir.join(&stage_entry_path).is_file();

    let mut files: BTreeMap<String, Vec<FolderFile>> = BTreeMap::new();
    for folder in EPISODE_SUBDIRS {
        let mut list = Vec::new();
        let sub_dir = dir.join(folder);
        if sub_dir.is_dir() {
            for entry in WalkDir::new(&sub_dir)
                .max_depth(3)
                .follow_links(false)
                .into_iter()
                .filter_map(std::result::Result::ok)
            {
                if entry.file_type().is_symlink() || !entry.file_type().is_file() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') || assets::is_blender_backup(&name) {
                    continue;
                }
                let Ok(rel) = entry.path().strip_prefix(&dir) else {
                    continue;
                };
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                list.push(FolderFile {
                    name,
                    relative_path: rel.to_string_lossy().replace('\\', "/"),
                    folder: folder.into(),
                    kind: storage::asset_kind(entry.path()).into(),
                    size,
                    modified_at: modified_iso(entry.path()),
                });
            }
        }
        list.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
        files.insert(folder.into(), list);
    }

    let render_jobs = db::list_render_jobs_by_document(root, &doc_rel)?;
    let tts_jobs: Vec<TtsJobRecord> = db::list_tts_jobs_by_document(root, &doc_rel)?;
    let mut shot_render_counts: BTreeMap<String, u32> = BTreeMap::new();
    for r in &render_jobs {
        *shot_render_counts.entry(r.shot_id.clone()).or_insert(0) += 1;
    }

    Ok(EpisodeDetail {
        dir_name,
        document_path: doc_rel,
        manifest,
        script_text,
        script_hash,
        has_notes,
        stage_entry_path,
        stage_entry_exists,
        files,
        total_render_jobs: render_jobs.len() as u32,
        total_tts_jobs: tts_jobs.len() as u32,
        shot_render_counts,
    })
}

/// Lightweight fingerprint of project files & SQLite mtime for GUI auto-refresh.
/// Skips Blender backups (`.blend1`), temp frames, and noisy logs to avoid UI thrashing.
pub fn project_fingerprint(root: &Path) -> Result<String> {
    let mut lines = Vec::new();
    for entry in WalkDir::new(root)
        .max_depth(4)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            let name = e.file_name().to_string_lossy();
            if e.depth() == 1 && name == ".drama-craft" {
                return true;
            }
            if matches!(
                name.as_ref(),
                "frames" | "logs" | "node_modules" | "target" | "dist"
            ) {
                return false;
            }
            !name.starts_with('.')
        })
        .filter_map(std::result::Result::ok)
    {
        if entry.file_type().is_symlink() || !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy();
        if assets::is_blender_backup(&name) {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(root) else {
            continue;
        };
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis())
            .unwrap_or(0);
        lines.push(format!(
            "{}:{}:{}",
            rel.to_string_lossy().replace('\\', "/"),
            meta.len(),
            mtime
        ));
    }
    lines.sort();
    let mut hasher = Sha256::new();
    for line in lines {
        hasher.update(line.as_bytes());
        hasher.update(b"\n");
    }
    Ok(format!("{:x}", hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn initializes_v3_episode_and_recalculates_frames_from_tts_duration() {
        let dir = tempdir().unwrap();
        let root = storage::create_project(dir.path(), "测试剧", None, None, None).unwrap();
        let detail = init_episode(&root, "1", "殿前归信").unwrap();
        assert_eq!(detail.dir_name, "0001-殿前归信");
        assert_eq!(detail.manifest.schema_version, 3);
        for sub in EPISODE_SUBDIRS {
            assert!(root.join("episodes/0001-殿前归信").join(sub).is_dir());
        }

        let manifest = upsert_shot(
            &root,
            "0001",
            "S0001",
            ShotPatch {
                title: Some("廊下接信".into()),
                scene_asset_id: Some("SCENE_PALACE".into()),
                lines: Some(vec![
                    DialogueLine {
                        line_id: "L01".into(),
                        character_id: "CHAR_QINMO".into(),
                        speaker: "秦墨".into(),
                        text: "封绳已经断了。".into(),
                        voice_override: None,
                        speed: 1.0,
                        emotion: String::new(),
                        pause_after_sec: 0.3,
                        start_offset_sec: 0.0,
                        audio_file: Some("配音/S0001_L01.wav".into()),
                        audio_hash: None,
                        duration_sec: Some(1.8),
                        lip_sync_file: None,
                        tts_status: "completed".into(),
                    },
                    DialogueLine {
                        line_id: "L02".into(),
                        character_id: "CHAR_QINMO".into(),
                        speaker: "秦墨".into(),
                        text: "有人先看过了。".into(),
                        voice_override: None,
                        speed: 1.0,
                        emotion: String::new(),
                        pause_after_sec: 0.25,
                        start_offset_sec: 0.0,
                        audio_file: Some("配音/S0001_L02.wav".into()),
                        audio_hash: None,
                        duration_sec: Some(1.5),
                        lip_sync_file: None,
                        tts_status: "completed".into(),
                    },
                ]),
                ..Default::default()
            },
        )
        .unwrap();

        let shot = &manifest.shots[0];
        // lead_in(0.2) + 1.8 + 0.3 + 1.5 + 0.25 + tail_out(0.35) = 4.4s -> ceil(4.4 * 24) = 106 frames
        assert!((shot.lines[0].start_offset_sec - 0.2).abs() < 0.001);
        assert!((shot.lines[1].start_offset_sec - 2.3).abs() < 0.001);
        assert!((shot.timing.duration_sec - 4.4).abs() < 0.001);
        assert_eq!(shot.timing.frame_end, 106);
    }
}

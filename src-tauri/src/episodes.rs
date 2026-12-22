use crate::{
    generation::{self, GenerationRecord},
    settings::{GenerationPolicy, GenerationPolicyOverride},
    storage::{self, AppError, Result, EPISODES_DIR, SHARED_ASSETS_DIR},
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

pub const MANIFEST_SCHEMA_VERSION: u32 = 2;
pub const EPISODE_SCRIPT_FILE: &str = "剧本.md";
pub const EPISODE_MANIFEST_FILE: &str = "manifest.json";
pub const EPISODE_NOTES_FILE: &str = "制作说明.md";
pub const EPISODE_SUBDIRS: [&str; 6] = ["配音", "素材", "验收", "音轨", "制作", "字幕"];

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

fn default_duration() -> i16 {
    10
}

fn default_task_mode() -> String {
    "reference".into()
}

fn default_aspect_ratio() -> String {
    "16:9".into()
}

fn now_iso() -> String {
    Local::now().to_rfc3339_opts(SecondsFormat::Secs, false)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalState {
    #[serde(default)]
    pub approved: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeApprovals {
    #[serde(default)]
    pub script: ApprovalState,
    #[serde(default)]
    pub upscale: ApprovalState,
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    pub prompt: String,
    #[serde(default = "default_duration")]
    pub duration: i16,
    #[serde(default = "default_aspect_ratio")]
    pub aspect_ratio: String,
    #[serde(default)]
    pub preferred_route: String,
    #[serde(default = "default_task_mode")]
    pub task_mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_frame: Option<String>,
    #[serde(default)]
    pub first_frame_prompt: String,
    #[serde(default)]
    pub first_frame_image_refs: Vec<String>,
    #[serde(default)]
    pub image_refs: Vec<String>,
    #[serde(default)]
    pub audio_refs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_draft: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_final: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_video: Option<String>,
    #[serde(default = "default_review_status")]
    pub review_status: String,
    #[serde(default)]
    pub review_note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_sheet: Option<String>,
}

impl Default for ShotManifest {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            status: default_shot_status(),
            summary: String::new(),
            prompt: String::new(),
            duration: default_duration(),
            aspect_ratio: default_aspect_ratio(),
            preferred_route: String::new(),
            task_mode: default_task_mode(),
            first_frame: None,
            first_frame_prompt: String::new(),
            first_frame_image_refs: Vec::new(),
            image_refs: Vec::new(),
            audio_refs: Vec::new(),
            selected_draft: None,
            selected_final: None,
            selected_video: None,
            review_status: default_review_status(),
            review_note: String::new(),
            contact_sheet: None,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotPatch {
    pub title: Option<String>,
    pub status: Option<String>,
    pub summary: Option<String>,
    pub prompt: Option<String>,
    pub duration: Option<i16>,
    pub aspect_ratio: Option<String>,
    pub preferred_route: Option<String>,
    pub task_mode: Option<String>,
    pub first_frame: Option<String>,
    pub first_frame_prompt: Option<String>,
    pub first_frame_image_refs: Option<Vec<String>>,
    pub image_refs: Option<Vec<String>>,
    pub audio_refs: Option<Vec<String>>,
    pub selected_draft: Option<String>,
    pub selected_final: Option<String>,
    pub selected_video: Option<String>,
    pub review_status: Option<String>,
    pub review_note: Option<String>,
    pub contact_sheet: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    pub approvals: EpisodeApprovals,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<GenerationPolicyOverride>,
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
    pub approvals: EpisodeApprovals,
    pub shot_count: usize,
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
    pub files: BTreeMap<String, Vec<FolderFile>>,
    pub total_jobs: u32,
    pub shot_attempts: BTreeMap<String, ShotAttemptCounts>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotAttemptCounts {
    pub draft: u32,
    pub final_tier: u32,
    pub manual: u32,
    pub total: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedAssetFile {
    pub name: String,
    pub category: String,
    pub relative_path: String,
    pub kind: String,
    pub size: u64,
    pub modified_at: String,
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

    // Exact dir match
    if let Some((name, path)) = entries.iter().find(|(n, _)| n == trimmed) {
        return Ok((name.clone(), path.clone()));
    }
    // Match manifest.episodeId or leading prefix `<id>-` / `<id>`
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
    let script_content = format!(
        "# 第{episode_id}集 {clean_title}\n\n## 本集概要\n\n> 在此概述本集核心目标、冲突与结果。\n\n## 新增资产与角色提示词\n\n> 跨集复用的角色/场景/机位图/道具请保存在项目根目录 `公共素材/`，并登记到 `assets.json`。\n\n## S0001 示例镜头\n\n- **故事走向**：待编写\n- **首帧思路**：待编写\n- **视频提示词**：待编写\n"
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
        approvals: EpisodeApprovals::default(),
        policy: None,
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
    if manifest.schema_version == 0 {
        manifest.schema_version = MANIFEST_SCHEMA_VERSION;
    }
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
        if shot.task_mode.trim().is_empty() {
            shot.task_mode = default_task_mode();
        }
    }
    let path = storage::safe_relative_path(root, &manifest_rel_path(&dir_name), false, false)?;
    debug_assert_eq!(path, dir.join(EPISODE_MANIFEST_FILE));
    storage::atomic_write(&path, &serde_json::to_vec_pretty(&manifest)?, false)?;
    Ok((dir_name, manifest))
}

pub fn set_approval(
    root: &Path,
    selector: &str,
    gate: &str,
    approved: bool,
    note: Option<String>,
) -> Result<EpisodeManifest> {
    let (dir_name, mut manifest) = read_manifest(root, selector)?;
    let state = ApprovalState {
        approved,
        updated_at: Some(now_iso()),
        note: note.unwrap_or_default().trim().to_owned(),
    };
    match gate.trim().to_ascii_lowercase().as_str() {
        "script" => {
            manifest.approvals.script = state;
            if approved && manifest.status == "draft" {
                manifest.status = "script_approved".into();
            } else if !approved && manifest.status == "script_approved" {
                manifest.status = "draft".into();
            }
        }
        "upscale" => {
            manifest.approvals.upscale = state;
            if approved {
                manifest.status = "upscale_approved".into();
            }
        }
        _ => {
            return Err(AppError::new(
                "input",
                format!("未知审批门：{gate}（可选 script 或 upscale）"),
            ));
        }
    }
    Ok(write_manifest(root, &dir_name, manifest)?.1)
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
    if let Some(v) = patch.prompt {
        shot.prompt = v;
    }
    if let Some(v) = patch.duration {
        shot.duration = v;
    }
    if let Some(v) = patch.aspect_ratio {
        if !v.trim().is_empty() {
            shot.aspect_ratio = v.trim().to_owned();
        }
    }
    if let Some(v) = patch.preferred_route {
        shot.preferred_route = v.trim().to_owned();
    }
    if let Some(v) = patch.task_mode {
        if !v.trim().is_empty() {
            shot.task_mode = v.trim().to_owned();
        }
    }
    if let Some(v) = patch.first_frame {
        shot.first_frame = opt_string_field(v);
    }
    if let Some(v) = patch.first_frame_prompt {
        shot.first_frame_prompt = v;
    }
    if let Some(v) = patch.first_frame_image_refs {
        shot.first_frame_image_refs = v
            .into_iter()
            .map(|item| item.trim().to_owned())
            .filter(|item| !item.is_empty())
            .collect();
    }
    if let Some(v) = patch.image_refs {
        shot.image_refs = v
            .into_iter()
            .map(|item| item.trim().to_owned())
            .filter(|item| !item.is_empty())
            .collect();
    }
    if let Some(v) = patch.audio_refs {
        shot.audio_refs = v
            .into_iter()
            .map(|item| item.trim().to_owned())
            .filter(|item| !item.is_empty())
            .collect();
    }
    if let Some(v) = patch.selected_draft {
        shot.selected_draft = opt_string_field(v);
    }
    if let Some(v) = patch.selected_final {
        shot.selected_final = opt_string_field(v);
    }
    if let Some(v) = patch.selected_video {
        shot.selected_video = opt_string_field(v);
    }
    if let Some(v) = patch.review_status {
        if !v.trim().is_empty() {
            shot.review_status = v.trim().to_owned();
        }
    }
    if let Some(v) = patch.review_note {
        shot.review_note = v;
    }
    if let Some(v) = patch.contact_sheet {
        shot.contact_sheet = opt_string_field(v);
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
            .filter(|s| s.selected_video.as_deref().is_some_and(|v| !v.is_empty()))
            .count();
        items.push(EpisodeSummary {
            episode_id: manifest.episode_id,
            title: manifest.title,
            status: manifest.status,
            document_path: document_rel_path(&dir_name),
            approvals: manifest.approvals,
            shot_count: manifest.shots.len(),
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

fn file_kind(path: &Path) -> String {
    if let Some(kind) = storage::media_kind(path) {
        return kind.into();
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "md" | "txt" | "json" | "csv" | "srt" | "ass" => "text".into(),
        _ => "other".into(),
    }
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

    let mut files: BTreeMap<String, Vec<FolderFile>> = BTreeMap::new();
    for folder in EPISODE_SUBDIRS {
        let mut list = Vec::new();
        let sub_dir = dir.join(folder);
        if sub_dir.is_dir() {
            for entry in WalkDir::new(&sub_dir)
                .max_depth(2)
                .follow_links(false)
                .into_iter()
                .filter_map(std::result::Result::ok)
            {
                if entry.file_type().is_symlink() || !entry.file_type().is_file() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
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
                    kind: file_kind(entry.path()),
                    size,
                    modified_at: modified_iso(entry.path()),
                });
            }
        }
        list.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
        files.insert(folder.into(), list);
    }

    let records = generation::list_by_document(root, &doc_rel)?;
    let (total_jobs, shot_attempts) = summarize_attempts(&records);

    Ok(EpisodeDetail {
        dir_name,
        document_path: doc_rel,
        manifest,
        script_text,
        script_hash,
        has_notes,
        files,
        total_jobs,
        shot_attempts,
    })
}

pub fn summarize_attempts(
    records: &[GenerationRecord],
) -> (u32, BTreeMap<String, ShotAttemptCounts>) {
    let mut map: BTreeMap<String, ShotAttemptCounts> = BTreeMap::new();
    for record in records {
        let entry = map.entry(record.shot_id.clone()).or_default();
        match record.tier.as_deref().unwrap_or("manual") {
            "draft" => entry.draft += 1,
            "final" => entry.final_tier += 1,
            _ => entry.manual += 1,
        }
        entry.total += 1;
    }
    (records.len() as u32, map)
}

pub fn check_submission_guardrails(
    root: &Path,
    selector: &str,
    _shot_id: &str,
    tier: &str,
    policy: &GenerationPolicy,
) -> Result<()> {
    let (dir_name, manifest) = read_manifest(root, selector)?;
    let normalized_tier = tier.trim().to_ascii_lowercase();
    if policy.require_script_approval && !manifest.approvals.script.approved {
        return Err(AppError::new(
            "approval_required",
            format!("分集 {dir_name} 尚未通过 Gate 1（剧本确认），请先在 DramaCraft 客户端点击「批准剧本」"),
        ));
    }
    if normalized_tier == "final"
        && policy.require_upscale_approval
        && !manifest.approvals.upscale.approved
    {
        return Err(AppError::new(
            "approval_required",
            format!("分集 {dir_name} 尚未通过 Gate 2（升高清确认），请先在 DramaCraft 客户端点击「批准升高清」"),
        ));
    }
    Ok(())
}

/// Sync a completed or failed generation into `manifest.json`.
pub fn sync_generation_to_manifest(
    root: &Path,
    selector: &str,
    record: &GenerationRecord,
    contact_sheet: Option<&str>,
) -> Result<Option<EpisodeManifest>> {
    let is_failed = matches!(
        record.status.as_str(),
        "failed" | "cancelled" | "download_failed" | "error"
    );
    let local_file = record.local_file.as_deref();
    if local_file.is_none() && !is_failed {
        return Ok(None);
    }
    let (dir_name, mut manifest) = read_manifest(root, selector)?;
    let Some(shot) = manifest.shots.iter_mut().find(|s| s.id == record.shot_id) else {
        return Ok(None);
    };
    let mut changed = false;
    if let Some(local_file) = local_file {
        let tier = record.tier.as_deref().unwrap_or("manual");
        match tier {
            "final" => {
                if shot.selected_final.is_none() {
                    shot.selected_final = Some(local_file.to_owned());
                }
                shot.selected_video = Some(local_file.to_owned());
                if shot.status != "approved" {
                    shot.status = "final_ready".into();
                }
                changed = true;
            }
            "draft" => {
                if shot.selected_draft.is_none() {
                    shot.selected_draft = Some(local_file.to_owned());
                    changed = true;
                }
                if shot.selected_video.is_none() {
                    shot.selected_video = Some(local_file.to_owned());
                    changed = true;
                }
                if matches!(shot.status.as_str(), "pending" | "drafting" | "failed") {
                    shot.status = "draft_ready".into();
                    changed = true;
                }
            }
            _ => {
                if shot.selected_video.is_none() {
                    shot.selected_video = Some(local_file.to_owned());
                    changed = true;
                }
                if matches!(shot.status.as_str(), "pending" | "generating" | "failed") {
                    shot.status = "draft_ready".into();
                    changed = true;
                }
            }
        }
        if let Some(sheet) = contact_sheet {
            shot.contact_sheet = Some(sheet.to_owned());
            changed = true;
        }
    } else if is_failed && shot.status != "approved" && shot.status != "failed" {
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

pub fn is_video_referenced_in_manifest(root: &Path, document: &str, reference: &str) -> bool {
    let Some(rest) = document.strip_prefix(&format!("{EPISODES_DIR}/")) else {
        return false;
    };
    let Some((dir_name, _)) = rest.split_once('/') else {
        return false;
    };
    let Ok((_, manifest)) = read_manifest(root, dir_name) else {
        return false;
    };
    manifest.finals.iter().any(|f| f.file == reference)
        || manifest.shots.iter().any(|s| {
            s.selected_video.as_deref() == Some(reference)
                || s.selected_draft.as_deref() == Some(reference)
                || s.selected_final.as_deref() == Some(reference)
        })
}

pub fn list_shared_assets(root: &Path) -> Result<Vec<SharedAssetFile>> {
    let shared_root = root.join(SHARED_ASSETS_DIR);
    if !shared_root.is_dir() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for entry in WalkDir::new(&shared_root)
        .max_depth(3)
        .follow_links(false)
        .into_iter()
        .filter_map(std::result::Result::ok)
    {
        if entry.file_type().is_symlink() || !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let Ok(rel_to_shared) = entry.path().strip_prefix(&shared_root) else {
            continue;
        };
        let category = rel_to_shared
            .components()
            .next()
            .and_then(|c| {
                (rel_to_shared.components().count() > 1)
                    .then(|| c.as_os_str().to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| "其他".into());
        let relative_path = format!(
            "{SHARED_ASSETS_DIR}/{}",
            rel_to_shared.to_string_lossy().replace('\\', "/")
        );
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        items.push(SharedAssetFile {
            name,
            category,
            relative_path,
            kind: file_kind(entry.path()),
            size,
            modified_at: modified_iso(entry.path()),
        });
    }
    items.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok(items)
}

/// Lightweight fingerprint of project files & SQLite mtime for GUI auto-refresh.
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
            !name.starts_with('.') && !matches!(name.as_ref(), "node_modules" | "target" | "dist")
        })
        .filter_map(std::result::Result::ok)
    {
        if entry.file_type().is_symlink() || !entry.file_type().is_file() {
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

pub fn episode_selector_from_document(document: &str) -> Option<&str> {
    let rest = document.strip_prefix(&format!("{EPISODES_DIR}/"))?;
    rest.split_once('/').map(|(dir, _)| dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn initializes_episode_and_enforces_approval_gates() {
        let dir = tempdir().unwrap();
        let root = storage::create_project(dir.path(), "测试剧", None, None, None).unwrap();
        let detail = init_episode(&root, "1", "殿前归信").unwrap();
        assert_eq!(detail.dir_name, "0001-殿前归信");
        assert_eq!(detail.document_path, "episodes/0001-殿前归信/剧本.md");
        for sub in EPISODE_SUBDIRS {
            assert!(root.join("episodes/0001-殿前归信").join(sub).is_dir());
        }
        let policy = GenerationPolicy::default();
        // Gate 1 blocks draft
        let err =
            check_submission_guardrails(&root, "0001", "S0001", "draft", &policy).unwrap_err();
        assert_eq!(err.code, "approval_required");

        // Approve Gate 1 -> draft passes, final blocked by Gate 2
        set_approval(&root, "0001", "script", true, Some("OK".into())).unwrap();
        check_submission_guardrails(&root, "0001", "S0001", "draft", &policy).unwrap();
        let err2 = check_submission_guardrails(&root, "1", "S0001", "final", &policy).unwrap_err();
        assert_eq!(err2.code, "approval_required");

        // Approve Gate 2 -> final passes
        set_approval(&root, "0001", "upscale", true, None).unwrap();
        check_submission_guardrails(&root, "0001-殿前归信", "S0001", "final", &policy).unwrap();

        // Failed generation marks shot as failed, and subsequent success restores draft_ready
        upsert_shot(
            &root,
            "0001",
            "S0001",
            ShotPatch {
                title: Some("廊下接信".into()),
                status: Some("drafting".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let failed_rec = GenerationRecord {
            task_id: "t-fail".into(),
            document: "episodes/0001-殿前归信/剧本.md".into(),
            shot_id: "S0001".into(),
            status: "failed".into(),
            prompt: "p".into(),
            duration: 10,
            resolution: "480p横(16:9)".into(),
            seed: None,
            image_refs: vec![],
            audio_refs: vec![],
            remote_url: None,
            local_file: None,
            error: Some("api error".into()),
            created_at: String::new(),
            updated_at: String::new(),
            provider: None,
            tier: Some("draft".into()),
            platform: None,
            model: None,
        };
        let after_fail = sync_generation_to_manifest(&root, "0001", &failed_rec, None)
            .unwrap()
            .unwrap();
        assert_eq!(after_fail.shots[0].status, "failed");

        let ok_rec = GenerationRecord {
            status: "completed".into(),
            local_file: Some("制作/0001_S0001.mp4".into()),
            error: None,
            ..failed_rec
        };
        let after_ok = sync_generation_to_manifest(&root, "0001", &ok_rec, None)
            .unwrap()
            .unwrap();
        assert_eq!(after_ok.shots[0].status, "draft_ready");
    }

    #[test]
    fn upserts_shots_and_resolves_shared_assets() {
        let dir = tempdir().unwrap();
        let root = storage::create_project(dir.path(), "测试剧", None, None, None).unwrap();
        init_episode(&root, "0001", "殿前归信").unwrap();
        fs::write(root.join("公共素材/角色/秦墨.png"), b"png").unwrap();
        fs::write(root.join("episodes/0001-殿前归信/素材/S0001.png"), b"png").unwrap();

        let manifest = upsert_shot(
            &root,
            "0001",
            "S0001",
            ShotPatch {
                title: Some("廊下接信".into()),
                duration: Some(12),
                first_frame: Some("素材/S0001.png".into()),
                image_refs: Some(vec![
                    "素材/S0001.png".into(),
                    "公共素材/角色/秦墨.png".into(),
                ]),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(manifest.shots.len(), 1);
        assert_eq!(manifest.shots[0].duration, 12);

        let local =
            storage::resolve_media(&root, "episodes/0001-殿前归信/剧本.md", "素材/S0001.png")
                .unwrap();
        assert!(local.exists);
        let shared = storage::resolve_media(
            &root,
            "episodes/0001-殿前归信/剧本.md",
            "公共素材/角色/秦墨.png",
        )
        .unwrap();
        assert!(shared.exists);
        let traversal = storage::resolve_media(
            &root,
            "episodes/0001-殿前归信/剧本.md",
            "../../公共素材/角色/秦墨.png",
        );
        assert!(traversal.is_err());
    }
}

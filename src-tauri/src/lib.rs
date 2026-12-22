pub mod audio;
pub mod episodes;
pub mod ffmpeg;
pub mod generation;
pub mod naming;
pub mod prefs;
pub mod service;
pub mod settings;
pub mod storage;
pub mod templates;
pub mod xiaoyunque;

use serde::Deserialize;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};
use storage::{AppError, Result};
use tauri::{Manager, State};
use tauri_plugin_opener::OpenerExt;

#[derive(Default)]
struct Sessions(Mutex<HashMap<String, PathBuf>>);

#[derive(serde::Serialize)]
struct Opened {
    handle: String,
    root: String,
    metadata: storage::ProjectMeta,
    warning: Option<String>,
}

fn app_data_dir(app: &tauri::AppHandle) -> Result<PathBuf> {
    if let Ok(custom) = std::env::var("DRAMACRAFT_DATA_DIR") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return Ok(PathBuf::from(trimmed));
        }
    }
    app.path()
        .app_data_dir()
        .map_err(|e| AppError::new("config", e.to_string()))
}

fn read_prefs(app: &tauri::AppHandle) -> Result<prefs::Preferences> {
    prefs::read_prefs_in(&app_data_dir(app)?)
}

fn write_prefs(app: &tauri::AppHandle, value: &prefs::Preferences) -> Result<()> {
    prefs::write_prefs_in(&app_data_dir(app)?, value)
}

fn touch_recent(app: &tauri::AppHandle, root: &Path, name: Option<&str>) -> Result<()> {
    let data_dir = app_data_dir(app)?;
    let mut p = prefs::read_prefs_in(&data_dir)?;
    let path = root.to_string_lossy().into_owned();
    let name = name
        .map(str::to_owned)
        .or_else(|| {
            p.recent
                .iter()
                .find(|item| item.path == path)
                .map(|item| item.name.clone())
        })
        .unwrap_or_else(|| {
            root.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        });
    let fallback_created = p
        .recent
        .iter()
        .find(|item| item.path == path)
        .and_then(|item| item.created_at.clone().or_else(|| item.updated_at.clone()))
        .or_else(|| {
            fs::metadata(root)
                .and_then(|meta| meta.created())
                .ok()
                .map(|time| chrono::DateTime::<chrono::Utc>::from(time).to_rfc3339())
        })
        .unwrap_or_else(|| chrono::Utc::now().to_rfc3339());
    prefs::upsert_recent(
        &mut p.recent,
        name,
        path,
        fallback_created,
        chrono::Utc::now().to_rfc3339(),
    );
    prefs::write_prefs_in(&data_dir, &p)
}

fn with_root<T>(
    state: &State<Sessions>,
    handle: &str,
    action: impl FnOnce(&Path) -> Result<T>,
) -> Result<T> {
    let sessions = state
        .0
        .lock()
        .map_err(|_| AppError::new("session", "项目会话不可用"))?;
    let root = sessions
        .get(handle)
        .ok_or_else(|| AppError::new("session", "请重新打开项目"))?;
    action(root)
}

fn root_for(state: &State<Sessions>, handle: &str) -> Result<PathBuf> {
    state
        .0
        .lock()
        .map_err(|_| AppError::new("session", "项目会话不可用"))?
        .get(handle)
        .cloned()
        .ok_or_else(|| AppError::new("session", "请重新打开项目"))
}

#[tauri::command]
fn inspect_directory(path: String) -> Result<Vec<storage::Candidate>> {
    let root = storage::canonical_directory(&PathBuf::from(path))?;
    if storage::is_project_dir(&root) {
        return Ok(Vec::new());
    }
    storage::candidates(&root)
}

#[tauri::command]
fn open_project(app: tauri::AppHandle, state: State<Sessions>, path: String) -> Result<Opened> {
    let root = storage::canonical_directory(&PathBuf::from(path))?;
    let (metadata, mut warning) = storage::load_project(&root)?;
    let _ = app
        .asset_protocol_scope()
        .allow_directory(Path::new(&storage::regular_path(&root)), true);
    let handle = uuid::Uuid::new_v4().to_string();
    state
        .0
        .lock()
        .map_err(|_| AppError::new("session", "项目会话不可用"))?
        .insert(handle.clone(), root.clone());
    if let Err(e) = touch_recent(&app, &root, Some(&metadata.name)) {
        warning = Some(format!(
            "{} 最近项目保存失败：{}",
            warning.unwrap_or_default(),
            e.message
        ));
    }
    Ok(Opened {
        handle,
        root: root.to_string_lossy().into_owned(),
        metadata,
        warning,
    })
}

#[tauri::command]
fn close_project(state: State<Sessions>, handle: String) -> Result<()> {
    state
        .0
        .lock()
        .map_err(|_| AppError::new("session", "项目会话不可用"))?
        .remove(&handle);
    Ok(())
}

#[tauri::command]
fn create_project(
    app: tauri::AppHandle,
    state: State<Sessions>,
    parent: String,
    name: String,
    character_directory: Option<String>,
    voice_directory: Option<String>,
) -> Result<Opened> {
    let data_dir = app_data_dir(&app)?;
    let char_opt = character_directory
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let voice_opt = voice_directory
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let root = storage::create_project(
        &PathBuf::from(&parent),
        &name,
        char_opt.map(Path::new),
        voice_opt.map(Path::new),
        Some(&data_dir),
    )?;
    let opened = open_project(app.clone(), state, root.to_string_lossy().into_owned())?;
    let mut p = prefs::read_prefs_in(&data_dir)?;
    p.new_project_directories = Some(prefs::NewProjectDirectories {
        parent,
        character_directory: char_opt.map(str::to_owned),
        voice_directory: voice_opt.unwrap_or_default().to_owned(),
    });
    prefs::write_prefs_in(&data_dir, &p)?;
    Ok(opened)
}

#[tauri::command]
fn scan_project(state: State<Sessions>, handle: String) -> Result<storage::Scan> {
    with_root(&state, &handle, storage::scan)
}

#[tauri::command]
fn project_fingerprint(state: State<Sessions>, handle: String) -> Result<String> {
    with_root(&state, &handle, episodes::project_fingerprint)
}

#[tauri::command]
fn list_shared_assets(
    state: State<Sessions>,
    handle: String,
) -> Result<Vec<episodes::SharedAssetFile>> {
    with_root(&state, &handle, episodes::list_shared_assets)
}

#[tauri::command]
fn update_project_policy(
    state: State<Sessions>,
    handle: String,
    policy: Option<settings::GenerationPolicyOverride>,
) -> Result<storage::ProjectMeta> {
    with_root(&state, &handle, |root| {
        storage::update_project_policy(root, policy)
    })
}

#[tauri::command]
fn read_document(
    state: State<Sessions>,
    handle: String,
    path: String,
) -> Result<storage::Snapshot> {
    with_root(&state, &handle, |root| storage::read_document(root, &path))
}

#[tauri::command]
fn save_document(
    state: State<Sessions>,
    handle: String,
    path: String,
    text: String,
    expected_hash: String,
) -> Result<storage::Snapshot> {
    with_root(&state, &handle, |root| {
        storage::save_document(root, &path, &text, &expected_hash)
    })
}

#[tauri::command]
fn list_episodes(state: State<Sessions>, handle: String) -> Result<Vec<episodes::EpisodeSummary>> {
    with_root(&state, &handle, episodes::list_episodes)
}

#[tauri::command]
fn init_episode(
    state: State<Sessions>,
    handle: String,
    episode_id: String,
    title: String,
) -> Result<episodes::EpisodeDetail> {
    with_root(&state, &handle, |root| {
        episodes::init_episode(root, &episode_id, &title)
    })
}

#[tauri::command]
fn load_episode(
    state: State<Sessions>,
    handle: String,
    episode: String,
) -> Result<episodes::EpisodeDetail> {
    with_root(&state, &handle, |root| {
        episodes::load_episode(root, &episode)
    })
}

#[tauri::command]
fn save_manifest(
    state: State<Sessions>,
    handle: String,
    episode: String,
    manifest: episodes::EpisodeManifest,
) -> Result<episodes::EpisodeManifest> {
    with_root(&state, &handle, |root| {
        Ok(episodes::write_manifest(root, &episode, manifest)?.1)
    })
}

#[tauri::command]
fn set_episode_approval(
    state: State<Sessions>,
    handle: String,
    episode: String,
    gate: String,
    approved: bool,
    note: Option<String>,
) -> Result<episodes::EpisodeManifest> {
    with_root(&state, &handle, |root| {
        episodes::set_approval(root, &episode, &gate, approved, note)
    })
}

#[tauri::command]
fn upsert_shot(
    state: State<Sessions>,
    handle: String,
    episode: String,
    shot_id: String,
    patch: episodes::ShotPatch,
) -> Result<episodes::EpisodeManifest> {
    with_root(&state, &handle, |root| {
        episodes::upsert_shot(root, &episode, &shot_id, patch)
    })
}

#[tauri::command]
fn delete_shot(
    state: State<Sessions>,
    handle: String,
    episode: String,
    shot_id: String,
) -> Result<episodes::EpisodeManifest> {
    with_root(&state, &handle, |root| {
        episodes::delete_shot(root, &episode, &shot_id)
    })
}

#[tauri::command]
async fn merge_episode_v2(
    state: State<'_, Sessions>,
    handle: String,
    episode: String,
    videos: Option<Vec<String>>,
    note: Option<String>,
) -> Result<service::MergeEpisodeResult> {
    let root = root_for(&state, &handle)?;
    let note = note.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        service::merge_episode(&root, &episode, videos.as_deref(), &note)
    })
    .await
    .map_err(|e| AppError::new("ffmpeg", e.to_string()))?
}

#[tauri::command]
async fn extract_contact_sheet(
    state: State<'_, Sessions>,
    handle: String,
    episode: String,
    video: String,
    cols: Option<u32>,
    rows: Option<u32>,
) -> Result<String> {
    let root = root_for(&state, &handle)?;
    tauri::async_runtime::spawn_blocking(move || {
        let (dir_name, _) = episodes::resolve_episode_dir(&root, &episode)?;
        let doc_rel = episodes::document_rel_path(&dir_name);
        ffmpeg::extract_contact_sheet(
            &root,
            &doc_rel,
            &video,
            cols.unwrap_or(3),
            rows.unwrap_or(2),
            None,
        )
    })
    .await
    .map_err(|e| AppError::new("ffmpeg", e.to_string()))?
}

#[tauri::command]
fn resolve_media(
    app: tauri::AppHandle,
    state: State<Sessions>,
    handle: String,
    document: String,
    reference: String,
) -> Result<storage::Media> {
    let media = with_root(&state, &handle, |root| {
        storage::resolve_media(root, &document, &reference)
    })?;
    if let Some(path) = media.path.as_deref() {
        let _ = app.asset_protocol_scope().allow_file(Path::new(path));
    }
    Ok(media)
}

#[tauri::command]
fn open_media(
    app: tauri::AppHandle,
    state: State<Sessions>,
    handle: String,
    document: String,
    reference: String,
) -> Result<()> {
    let media = with_root(&state, &handle, |root| {
        storage::resolve_media(root, &document, &reference)
    })?;
    let Some(path) = media.path else {
        return Err(AppError::new("media", "文件在本机不存在"));
    };
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|e| AppError::new("media", e.to_string()))
}

#[tauri::command]
fn import_generation_media(
    state: State<Sessions>,
    handle: String,
    document: String,
    source: String,
    shot_id: String,
    slot: String,
) -> Result<String> {
    with_root(&state, &handle, |root| {
        generation::import_media(root, &document, &source, &shot_id, &slot)
    })
}

#[tauri::command]
fn replace_shared_asset(
    state: State<Sessions>,
    handle: String,
    source: String,
    relative_path: String,
) -> Result<String> {
    let normalized = relative_path.trim().replace('\\', "/");
    if normalized.is_empty()
        || !normalized.starts_with("公共素材/")
        || normalized
            .split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(AppError::new(
            "media",
            "只能替换项目 公共素材/ 目录内的文件",
        ));
    }
    let src_path = Path::new(source.trim());
    if !src_path.is_file() {
        return Err(AppError::new("media", "所选源文件不存在"));
    }
    with_root(&state, &handle, |root| {
        let mut target = root.to_path_buf();
        for seg in normalized.split('/') {
            target.push(seg);
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| AppError::new("media", format!("创建目标目录失败：{e}")))?;
        }
        std::fs::copy(src_path, &target)
            .map_err(|e| AppError::new("media", format!("覆盖素材文件失败：{e}")))?;
        Ok(storage::regular_path(&target))
    })
}

fn shared_asset_target(root: &Path, relative_path: &str) -> Result<std::path::PathBuf> {
    let normalized = relative_path.trim().replace('\\', "/");
    if normalized.is_empty()
        || !normalized.starts_with("公共素材/")
        || normalized
            .split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(AppError::new(
            "media",
            "只能操作项目 公共素材/ 目录内的文件",
        ));
    }
    let mut target = root.to_path_buf();
    for seg in normalized.split('/') {
        target.push(seg);
    }
    Ok(target)
}

fn project_media_target(
    root: &Path,
    document: &str,
    reference: &str,
) -> Result<std::path::PathBuf> {
    let norm_ref = reference.trim().replace('\\', "/");
    if norm_ref.is_empty()
        || norm_ref
            .split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(AppError::new("media", "无效的素材路径"));
    }
    let mut target = root.to_path_buf();
    if norm_ref.starts_with("公共素材/") || document.trim().is_empty() {
        for seg in norm_ref.split('/') {
            target.push(seg);
        }
    } else {
        let norm_doc = document.trim().replace('\\', "/");
        if norm_doc
            .split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..")
        {
            return Err(AppError::new("media", "无效的分集文档路径"));
        }
        let doc_parent = Path::new(&norm_doc)
            .parent()
            .unwrap_or_else(|| Path::new(""));
        for comp in doc_parent.components() {
            target.push(comp);
        }
        for seg in norm_ref.split('/') {
            target.push(seg);
        }
    }
    Ok(target)
}

fn copy_file_to_clipboard(path: &str) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let escaped = path.replace('\'', "''");
        let is_image = matches!(
            Path::new(path)
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
                .as_deref(),
            Some("png" | "jpg" | "jpeg" | "bmp" | "webp" | "gif")
        );
        let script = if is_image {
            format!(
                "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; \
                 $p = '{escaped}'; \
                 $data = New-Object System.Windows.Forms.DataObject; \
                 $files = New-Object System.Collections.Specialized.StringCollection; \
                 [void]$files.Add($p); \
                 $data.SetFileDropList($files); \
                 try {{ $img = [System.Drawing.Image]::FromFile($p); $data.SetImage($img); }} catch {{}}; \
                 [System.Windows.Forms.Clipboard]::SetDataObject($data, $true);"
            )
        } else {
            format!(
                "Add-Type -AssemblyName System.Windows.Forms; \
                 $files = New-Object System.Collections.Specialized.StringCollection; \
                 [void]$files.Add('{escaped}'); \
                 [System.Windows.Forms.Clipboard]::SetFileDropList($files);"
            )
        };
        let status = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| AppError::new("media", format!("复制文件失败：{e}")))?;
        if !status.success() {
            return Err(AppError::new("media", "复制文件到剪贴板失败"));
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        Err(AppError::new("media", "当前系统暂不支持直接复制文件"))
    }
}

fn reveal_file_in_os(target: &Path) -> Result<()> {
    let path_str = storage::regular_path(target);
    #[cfg(target_os = "windows")]
    {
        let mut cmd = std::process::Command::new("explorer");
        if target.is_file() {
            cmd.arg(format!("/select,{path_str}"));
        } else if let Some(parent) = target.parent() {
            cmd.arg(storage::regular_path(parent));
        } else {
            cmd.arg(path_str);
        }
        cmd.spawn()
            .map_err(|e| AppError::new("media", format!("打开目录失败：{e}")))?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let dir = target.parent().unwrap_or(target);
        std::process::Command::new("open")
            .arg(dir)
            .spawn()
            .map_err(|e| AppError::new("media", format!("打开目录失败：{e}")))?;
        Ok(())
    }
}

#[tauri::command]
fn replace_project_media(
    state: State<Sessions>,
    handle: String,
    document: String,
    source: String,
    reference: String,
) -> Result<String> {
    let src_path = Path::new(source.trim());
    if !src_path.is_file() {
        return Err(AppError::new("media", "所选源文件不存在"));
    }
    with_root(&state, &handle, |root| {
        let target = project_media_target(root, &document, &reference)?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| AppError::new("media", format!("创建目标目录失败：{e}")))?;
        }
        std::fs::copy(src_path, &target)
            .map_err(|e| AppError::new("media", format!("覆盖素材文件失败：{e}")))?;
        Ok(storage::regular_path(&target))
    })
}

#[tauri::command]
fn copy_project_media(
    state: State<Sessions>,
    handle: String,
    document: String,
    reference: String,
) -> Result<()> {
    let path = with_root(&state, &handle, |root| {
        let target = project_media_target(root, &document, &reference)?;
        if !target.is_file() {
            return Err(AppError::new("media", "文件在本机不存在"));
        }
        Ok(storage::regular_path(&target))
    })?;
    copy_file_to_clipboard(&path)
}

#[tauri::command]
fn copy_project_media_batch(
    state: State<Sessions>,
    handle: String,
    document: String,
    references: Vec<String>,
) -> Result<usize> {
    let paths = with_root(&state, &handle, |root| {
        let mut out = Vec::new();
        for reference in references {
            if let Ok(target) = project_media_target(root, &document, &reference) {
                if target.is_file() {
                    out.push(storage::regular_path(&target));
                }
            }
        }
        Ok(out)
    })?;
    if paths.is_empty() {
        return Err(AppError::new("media", "没有可复制的本地文件"));
    }
    if paths.len() == 1 {
        copy_file_to_clipboard(&paths[0])?;
        return Ok(1);
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let adds = paths
            .iter()
            .map(|p| format!("[void]$files.Add('{}');", p.replace('\'', "''")))
            .collect::<Vec<_>>()
            .join(" ");
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $files = New-Object System.Collections.Specialized.StringCollection; \
             {adds} \
             [System.Windows.Forms.Clipboard]::SetFileDropList($files);"
        );
        let status = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| AppError::new("media", format!("批量复制文件失败：{e}")))?;
        if !status.success() {
            return Err(AppError::new("media", "批量复制文件到剪贴板失败"));
        }
        Ok(paths.len())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err(AppError::new("media", "当前系统暂不支持批量复制文件"))
    }
}

#[tauri::command]
fn reveal_project_media(
    state: State<Sessions>,
    handle: String,
    document: String,
    reference: String,
) -> Result<()> {
    let target = with_root(&state, &handle, |root| {
        project_media_target(root, &document, &reference)
    })?;
    reveal_file_in_os(&target)
}

#[tauri::command]
fn copy_shared_asset(state: State<Sessions>, handle: String, relative_path: String) -> Result<()> {
    let path = with_root(&state, &handle, |root| {
        let target = shared_asset_target(root, &relative_path)?;
        if !target.is_file() {
            return Err(AppError::new("media", "文件在本机不存在"));
        }
        Ok(storage::regular_path(&target))
    })?;
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let escaped = path.replace('\'', "''");
        let is_image = matches!(
            Path::new(&path)
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
                .as_deref(),
            Some("png" | "jpg" | "jpeg" | "bmp" | "webp" | "gif")
        );
        let script = if is_image {
            format!(
                "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; \
                 $p = '{escaped}'; \
                 $data = New-Object System.Windows.Forms.DataObject; \
                 $files = New-Object System.Collections.Specialized.StringCollection; \
                 [void]$files.Add($p); \
                 $data.SetFileDropList($files); \
                 try {{ $img = [System.Drawing.Image]::FromFile($p); $data.SetImage($img); }} catch {{}}; \
                 [System.Windows.Forms.Clipboard]::SetDataObject($data, $true);"
            )
        } else {
            format!(
                "Add-Type -AssemblyName System.Windows.Forms; \
                 $files = New-Object System.Collections.Specialized.StringCollection; \
                 [void]$files.Add('{escaped}'); \
                 [System.Windows.Forms.Clipboard]::SetFileDropList($files);"
            )
        };
        let status = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| AppError::new("media", format!("复制文件失败：{e}")))?;
        if !status.success() {
            return Err(AppError::new("media", "复制文件到剪贴板失败"));
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        Err(AppError::new("media", "当前系统暂不支持直接复制图片文件"))
    }
}

#[tauri::command]
fn reveal_shared_asset(
    state: State<Sessions>,
    handle: String,
    relative_path: String,
) -> Result<()> {
    let target = with_root(&state, &handle, |root| {
        shared_asset_target(root, &relative_path)
    })?;
    let path_str = storage::regular_path(&target);
    #[cfg(target_os = "windows")]
    {
        let mut cmd = std::process::Command::new("explorer");
        if target.is_file() {
            cmd.arg(format!("/select,{path_str}"));
        } else if let Some(parent) = target.parent() {
            cmd.arg(storage::regular_path(parent));
        } else {
            cmd.arg(path_str);
        }
        cmd.spawn()
            .map_err(|e| AppError::new("media", format!("打开目录失败：{e}")))?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let dir = target.parent().unwrap_or(target.as_path());
        std::process::Command::new("open")
            .arg(dir)
            .spawn()
            .map_err(|e| AppError::new("media", format!("打开目录失败：{e}")))?;
        Ok(())
    }
}

#[tauri::command]
fn get_preferences(app: tauri::AppHandle) -> Result<prefs::PublicPreferences> {
    let data_dir = app_data_dir(&app)?;
    let p = prefs::read_prefs_in(&data_dir)?;
    Ok(prefs::public_preferences(&p, &data_dir))
}

#[tauri::command]
fn remove_recent(app: tauri::AppHandle, path: String) -> Result<prefs::PublicPreferences> {
    let data_dir = app_data_dir(&app)?;
    let mut p = prefs::read_prefs_in(&data_dir)?;
    p.recent.retain(|item| item.path != path);
    prefs::write_prefs_in(&data_dir, &p)?;
    Ok(prefs::public_preferences(&p, &data_dir))
}

#[tauri::command]
fn rename_recent(
    app: tauri::AppHandle,
    path: String,
    name: String,
    rename_folder: bool,
) -> Result<prefs::PublicPreferences> {
    let data_dir = app_data_dir(&app)?;
    let mut p = prefs::read_prefs_in(&data_dir)?;
    let new_path = storage::rename_project(Path::new(&path), &name, rename_folder)?;
    let item = p
        .recent
        .iter_mut()
        .find(|item| item.path == path)
        .ok_or_else(|| AppError::new("project", "项目不在最近项目列表中"))?;
    item.name = name;
    item.path = new_path.to_string_lossy().into_owned();
    item.updated_at = Some(chrono::Utc::now().to_rfc3339());
    prefs::write_prefs_in(&data_dir, &p)?;
    Ok(prefs::public_preferences(&p, &data_dir))
}

#[tauri::command]
fn default_voice_directory(app: tauri::AppHandle) -> Result<String> {
    let bundled = app
        .path()
        .resource_dir()
        .map_err(|e| AppError::new("resource", e.to_string()))?
        .join("voices");
    let development = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/voices");
    let path = if bundled.is_dir() {
        bundled
    } else if development.is_dir() {
        development
    } else {
        return Err(AppError::new(
            "resource",
            "内置声音资源目录缺失，请手动选择声音目录",
        ));
    };
    Ok(storage::regular_path(&fs::canonicalize(path)?))
}

#[tauri::command]
fn cli_executable_path() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    #[cfg(windows)]
    let name = "drama-craft-cli.exe";
    #[cfg(not(windows))]
    let name = "drama-craft-cli";
    let candidate = dir.join(name);
    candidate
        .is_file()
        .then(|| storage::regular_path(&candidate))
}

#[tauri::command]
fn open_directory(app: tauri::AppHandle, path: String) -> Result<()> {
    let path = storage::canonical_directory(&PathBuf::from(path))?;
    app.opener()
        .open_path(path.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|e| AppError::new("path", e.to_string()))
}

#[tauri::command]
fn open_in_terminal(path: String) -> Result<()> {
    let path = storage::canonical_directory(&PathBuf::from(path))?;
    let cli_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(PathBuf::from));
    let extended_path = cli_dir.and_then(|dir| {
        let mut paths = vec![PathBuf::from(storage::regular_path(&dir))];
        if let Some(existing) = std::env::var_os("PATH") {
            paths.extend(std::env::split_paths(&existing));
        }
        std::env::join_paths(paths).ok()
    });
    #[cfg(target_os = "windows")]
    {
        let directory = storage::regular_path(&path);
        let mut cmd = std::process::Command::new("cmd");
        cmd.current_dir(directory);
        if let Some(joined) = extended_path {
            cmd.env("PATH", joined);
        }
        cmd.args(["/c", "start", "", "powershell", "-NoExit"])
            .spawn()
            .map_err(|e| AppError::new("terminal", e.to_string()))?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        let mut cmd = std::process::Command::new("open");
        if let Some(joined) = extended_path {
            cmd.env("PATH", joined);
        }
        cmd.arg("-a")
            .arg("Terminal")
            .arg(&path)
            .spawn()
            .map_err(|e| AppError::new("terminal", e.to_string()))?;
    }
    Ok(())
}

#[tauri::command]
fn get_generation_settings(app: tauri::AppHandle) -> Result<settings::Configuration> {
    Ok(prefs::resolved_generation_config(&read_prefs(&app)?).0)
}

#[tauri::command]
fn get_model_catalog(
    app: tauri::AppHandle,
    state: State<Sessions>,
    handle: Option<String>,
) -> Result<prefs::ModelCatalog> {
    let p = read_prefs(&app)?;
    let project_override = if let Some(h) = handle {
        let root = root_for(&state, &h)?;
        storage::load_project(&root)
            .ok()
            .and_then(|(m, _)| m.policy)
    } else {
        None
    };
    Ok(prefs::model_catalog(&p, project_override.as_ref(), None))
}

#[tauri::command]
fn get_generation_authorization(app: tauri::AppHandle, provider_id: String) -> Result<String> {
    let p = read_prefs(&app)?;
    let (config, provider_tokens) = prefs::resolved_generation_config(&p);
    if !config
        .providers
        .iter()
        .any(|provider| provider.id == provider_id)
    {
        return Err(AppError::new("config", "密钥没有对应的平台账号"));
    }
    Ok(provider_tokens
        .get(&provider_id)
        .cloned()
        .unwrap_or_default())
}

#[tauri::command]
async fn check_provider_balance(
    app: tauri::AppHandle,
    provider_id: String,
) -> Result<xiaoyunque::ProviderBalance> {
    let p = read_prefs(&app)?;
    service::check_balance(&p, &provider_id).await
}

#[tauri::command]
fn set_generation_settings(
    app: tauri::AppHandle,
    configuration: settings::Configuration,
    authorizations: HashMap<String, String>,
) -> Result<settings::Configuration> {
    let mut config = configuration.normalize()?;
    let mut p = read_prefs(&app)?;
    let (_, migrated_tokens) = prefs::resolved_generation_config(&p);
    for (id, token) in migrated_tokens {
        p.provider_authorizations.entry(id).or_insert(token);
    }
    prefs::update_provider_authorizations(&mut p, &config, authorizations)?;
    for provider in &mut config.providers {
        provider.has_authorization = !prefs::provider_authorization(&p, &provider.id).is_empty();
    }
    for profile in &mut config.profiles {
        profile.has_authorization =
            !prefs::provider_authorization(&p, &profile.provider_id).is_empty();
    }
    p.generation_configuration = config.clone();
    p.generation_authorizations.clear();
    p.generation_base_url.clear();
    p.audio_configuration = audio::Configuration::default();
    p.audio_authorizations.clear();
    write_prefs(&app, &p)?;
    Ok(config)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManualSubmitPayload {
    episode: String,
    shot_id: String,
    route_id: String,
    tier: Option<String>,
    resolution: String,
    duration: i16,
    prompt: String,
    seed: Option<i64>,
    task_mode: Option<String>,
    image_refs: Vec<String>,
    audio_refs: Vec<String>,
}

/// Manual trigger from the desktop review workbench (bypasses agent approval gates,
/// while still logging into the shared SQLite ledger and updating manifest on finish).
#[tauri::command]
async fn submit_generation(
    app: tauri::AppHandle,
    state: State<'_, Sessions>,
    handle: String,
    payload: ManualSubmitPayload,
) -> Result<service::SubmitVideoResult> {
    let root = root_for(&state, &handle)?;
    let p = read_prefs(&app)?;
    service::submit_video(
        &root,
        &p,
        service::SubmitVideoRequest {
            episode: payload.episode,
            shot_id: payload.shot_id,
            route: Some(payload.route_id),
            tier: payload.tier.unwrap_or_else(|| "manual".into()),
            resolution: Some(payload.resolution),
            duration: Some(payload.duration),
            prompt: Some(payload.prompt),
            seed: payload.seed,
            task_mode: payload.task_mode,
            image_refs: Some(payload.image_refs),
            audio_refs: Some(payload.audio_refs),
            enforce_guardrails: false,
        },
    )
    .await
}

#[tauri::command]
async fn poll_generation(
    app: tauri::AppHandle,
    state: State<'_, Sessions>,
    handle: String,
    task_id: String,
) -> Result<generation::GenerationRecord> {
    let root = root_for(&state, &handle)?;
    let p = read_prefs(&app)?;
    Ok(service::poll_task(&root, &p, &task_id, false).await?.0)
}

#[tauri::command]
async fn poll_all_active(
    app: tauri::AppHandle,
    state: State<'_, Sessions>,
    handle: String,
    episode: Option<String>,
) -> Result<Vec<generation::GenerationRecord>> {
    let root = root_for(&state, &handle)?;
    let p = read_prefs(&app)?;
    let records = if let Some(ep) = episode.as_deref().filter(|s| !s.trim().is_empty()) {
        let (dir_name, _) = episodes::resolve_episode_dir(&root, ep)?;
        generation::list_by_document(&root, &episodes::document_rel_path(&dir_name))?
    } else {
        generation::list_all(&root, 200)?
    };
    let mut updated = Vec::new();
    for item in records
        .into_iter()
        .filter(|r| !generation::is_terminal_status(&r.status))
    {
        if let Ok((rec, _)) = service::poll_task(&root, &p, &item.task_id, false).await {
            updated.push(rec);
        }
    }
    Ok(updated)
}

#[tauri::command]
fn generation_history(
    state: State<Sessions>,
    handle: String,
    document: String,
    shot_id: String,
) -> Result<Vec<generation::GenerationRecord>> {
    with_root(&state, &handle, |root| {
        generation::history(root, &document, &shot_id)
    })
}

#[tauri::command]
fn list_episode_generations(
    state: State<Sessions>,
    handle: String,
    episode: String,
) -> Result<Vec<generation::GenerationRecord>> {
    with_root(&state, &handle, |root| {
        let (dir_name, _) = episodes::resolve_episode_dir(root, &episode)?;
        generation::list_by_document(root, &episodes::document_rel_path(&dir_name))
    })
}

#[tauri::command]
fn list_all_generations(
    state: State<Sessions>,
    handle: String,
    limit: Option<usize>,
) -> Result<Vec<generation::GenerationRecord>> {
    with_root(&state, &handle, |root| {
        generation::list_all(root, limit.unwrap_or(200))
    })
}

#[tauri::command]
fn delete_generation(
    state: State<Sessions>,
    handle: String,
    document: String,
    shot_id: String,
    task_id: String,
) -> Result<()> {
    with_root(&state, &handle, |root| {
        generation::delete(root, &document, &shot_id, &task_id)
    })
}

#[tauri::command]
fn trim_media(
    state: State<Sessions>,
    handle: String,
    document: String,
    reference: String,
    start: f64,
    end: f64,
) -> Result<storage::Media> {
    with_root(&state, &handle, |root| {
        ffmpeg::trim_video(root, &document, &reference, start, end)
    })
}

#[tauri::command]
fn export_video_frame(
    state: State<Sessions>,
    handle: String,
    document: String,
    reference: String,
    time: f64,
    destination: String,
) -> Result<()> {
    with_root(&state, &handle, |root| {
        ffmpeg::export_frame(root, &document, &reference, time, &destination)
    })
}

#[tauri::command]
fn export_video_tail_frame(
    state: State<Sessions>,
    handle: String,
    document: String,
    reference: String,
    end: f64,
    destination: String,
) -> Result<()> {
    with_root(&state, &handle, |root| {
        ffmpeg::export_tail_frame(root, &document, &reference, end, &destination)
    })
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Sessions::default())
        .invoke_handler(tauri::generate_handler![
            inspect_directory,
            open_project,
            close_project,
            create_project,
            scan_project,
            project_fingerprint,
            list_shared_assets,
            update_project_policy,
            read_document,
            save_document,
            list_episodes,
            init_episode,
            load_episode,
            save_manifest,
            set_episode_approval,
            upsert_shot,
            delete_shot,
            merge_episode_v2,
            extract_contact_sheet,
            resolve_media,
            open_media,
            import_generation_media,
            replace_shared_asset,
            copy_shared_asset,
            reveal_shared_asset,
            replace_project_media,
            copy_project_media,
            copy_project_media_batch,
            reveal_project_media,
            get_preferences,
            remove_recent,
            rename_recent,
            default_voice_directory,
            cli_executable_path,
            open_directory,
            open_in_terminal,
            get_generation_settings,
            get_model_catalog,
            get_generation_authorization,
            check_provider_balance,
            set_generation_settings,
            submit_generation,
            poll_generation,
            poll_all_active,
            generation_history,
            list_episode_generations,
            list_all_generations,
            delete_generation,
            trim_media,
            export_video_frame,
            export_video_tail_frame
        ])
        .run(tauri::generate_context!())
        .expect("Unable to start DramaCraft");
}

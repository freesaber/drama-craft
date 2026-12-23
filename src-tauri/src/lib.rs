pub mod assets;
pub mod blender;
pub mod db;
pub mod episodes;
pub mod ffmpeg;
pub mod lipsync;
pub mod naming;
pub mod prefs;
pub mod render_worker_client;
pub mod service;
pub mod settings;
pub mod storage;
pub mod templates;
pub mod tts;
pub mod xiaoyunque;

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use storage::{AppError, Result};
use tauri::{Manager, State};
use tauri_plugin_opener::OpenerExt;

#[derive(Default)]
struct Sessions(Mutex<HashMap<String, PathBuf>>);

#[derive(Default)]
struct CancelRegistry(Mutex<HashMap<String, Arc<AtomicBool>>>);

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

fn project_media_target(root: &Path, document: &str, reference: &str) -> Result<PathBuf> {
    let norm_ref = reference.trim().replace('\\', "/");
    if norm_ref.is_empty()
        || norm_ref
            .split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(AppError::new("media", "无效的素材路径"));
    }
    if norm_ref.starts_with(&format!("{}/", storage::SHARED_ASSETS_DIR))
        || document.trim().is_empty()
    {
        return storage::safe_relative_path(root, &norm_ref, false, false);
    }
    let norm_doc = document.trim().replace('\\', "/");
    let doc_parent = Path::new(&norm_doc)
        .parent()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    let combined = if doc_parent.is_empty() {
        norm_ref
    } else {
        format!("{doc_parent}/{norm_ref}")
    };
    storage::safe_relative_path(root, &combined, false, false)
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
) -> Result<Vec<assets::SharedAssetFile>> {
    with_root(&state, &handle, assets::list_shared_assets)
}

#[tauri::command]
fn read_assets_catalog(state: State<Sessions>, handle: String) -> Result<assets::AssetCatalog> {
    with_root(&state, &handle, assets::read_assets)
}

#[tauri::command]
fn upsert_asset(
    state: State<Sessions>,
    handle: String,
    entry: assets::AssetEntry,
) -> Result<assets::AssetCatalog> {
    with_root(&state, &handle, |root| assets::upsert_asset(root, entry))
}

#[tauri::command]
fn delete_asset(
    state: State<Sessions>,
    handle: String,
    asset_id: String,
) -> Result<assets::AssetCatalog> {
    with_root(&state, &handle, |root| {
        assets::delete_asset(root, &asset_id)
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
fn replace_shared_asset(
    state: State<Sessions>,
    handle: String,
    source: String,
    relative_path: String,
) -> Result<String> {
    let src_path = Path::new(source.trim());
    if !src_path.is_file() {
        return Err(AppError::new("media", "所选源文件不存在"));
    }
    with_root(&state, &handle, |root| {
        let target = storage::safe_shared_asset_path(root, &relative_path, false)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| AppError::new("media", format!("创建目标目录失败：{e}")))?;
        }
        fs::copy(src_path, &target)
            .map_err(|e| AppError::new("media", format!("覆盖素材文件失败：{e}")))?;
        Ok(storage::regular_path(&target))
    })
}

#[tauri::command]
fn copy_shared_asset(state: State<Sessions>, handle: String, relative_path: String) -> Result<()> {
    let path = with_root(&state, &handle, |root| {
        let target = storage::safe_shared_asset_path(root, &relative_path, true)?;
        Ok(storage::regular_path(&target))
    })?;
    copy_file_to_clipboard(&path)
}

#[tauri::command]
fn reveal_shared_asset(
    state: State<Sessions>,
    handle: String,
    relative_path: String,
) -> Result<()> {
    let target = with_root(&state, &handle, |root| {
        storage::safe_shared_asset_path(root, &relative_path, false)
    })?;
    reveal_file_in_os(&target)
}

#[tauri::command]
fn open_in_blender(
    app: tauri::AppHandle,
    state: State<Sessions>,
    handle: String,
    document: String,
    reference: String,
) -> Result<()> {
    let p = read_prefs(&app)?;
    let target = with_root(&state, &handle, |root| {
        project_media_target(root, &document, &reference)
    })?;
    blender::open_in_blender(&p.blender, &target)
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
            fs::create_dir_all(parent)
                .map_err(|e| AppError::new("media", format!("创建目标目录失败：{e}")))?;
        }
        fs::copy(src_path, &target)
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
fn detect_blender(
    app: tauri::AppHandle,
    override_path: Option<String>,
) -> Result<blender::BlenderInfo> {
    let p = read_prefs(&app)?;
    let target = override_path
        .as_deref()
        .unwrap_or(&p.blender.executable_path);
    Ok(blender::detect_blender(target))
}

#[tauri::command]
fn get_api_settings(app: tauri::AppHandle) -> Result<settings::Configuration> {
    Ok(prefs::resolved_api_config(&read_prefs(&app)?).0)
}

#[tauri::command]
fn get_model_catalog(app: tauri::AppHandle) -> Result<prefs::ModelCatalog> {
    Ok(prefs::model_catalog(&read_prefs(&app)?))
}

#[tauri::command]
fn get_provider_authorization(app: tauri::AppHandle, provider_id: String) -> Result<String> {
    let p = read_prefs(&app)?;
    let (config, tokens) = prefs::resolved_api_config(&p);
    if !config.providers.iter().any(|prov| prov.id == provider_id) {
        return Err(AppError::new("config", "密钥没有对应的平台账号"));
    }
    Ok(tokens.get(&provider_id).cloned().unwrap_or_default())
}

#[tauri::command]
fn save_studio_settings(
    app: tauri::AppHandle,
    configuration: settings::Configuration,
    authorizations: HashMap<String, String>,
    blender_config: settings::BlenderConfig,
) -> Result<prefs::ModelCatalog> {
    let mut cfg = configuration.normalize()?;
    let mut p = read_prefs(&app)?;
    prefs::update_provider_authorizations(&mut p, &cfg, authorizations)?;
    for prov in &mut cfg.providers {
        prov.has_authorization = !prefs::provider_authorization(&p, &prov.id).is_empty();
    }
    for prof in &mut cfg.profiles {
        prof.has_authorization = !prefs::provider_authorization(&p, &prof.provider_id).is_empty();
    }
    p.api_configuration = cfg;
    p.blender = blender_config.normalize();
    write_prefs(&app, &p)?;
    Ok(prefs::model_catalog(&p))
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
async fn synthesize_shot_tts(
    app: tauri::AppHandle,
    state: State<'_, Sessions>,
    handle: String,
    episode: String,
    shot_id: String,
    line_id: Option<String>,
    route_id: Option<String>,
    force: Option<bool>,
) -> Result<Vec<db::TtsJobRecord>> {
    let root = root_for(&state, &handle)?;
    let p = read_prefs(&app)?;
    service::synthesize_shot(
        &root,
        &p,
        &episode,
        &shot_id,
        line_id.as_deref(),
        route_id.as_deref(),
        force.unwrap_or(false),
    )
    .await
}

#[tauri::command]
async fn synthesize_episode_tts(
    app: tauri::AppHandle,
    state: State<'_, Sessions>,
    handle: String,
    episode: String,
    route_id: Option<String>,
    force: Option<bool>,
) -> Result<Vec<db::TtsJobRecord>> {
    let root = root_for(&state, &handle)?;
    let p = read_prefs(&app)?;
    service::synthesize_episode(
        &root,
        &p,
        &episode,
        route_id.as_deref(),
        force.unwrap_or(false),
    )
    .await
}

#[tauri::command]
fn import_line_audio(
    state: State<Sessions>,
    handle: String,
    episode: String,
    shot_id: String,
    line_id: String,
    source: String,
) -> Result<db::TtsJobRecord> {
    with_root(&state, &handle, |root| {
        tts::import_line_audio(root, &episode, &shot_id, &line_id, Path::new(source.trim()))
    })
}

#[tauri::command]
async fn submit_render(
    app: tauri::AppHandle,
    state: State<'_, Sessions>,
    cancels: State<'_, CancelRegistry>,
    handle: String,
    request: service::SubmitRenderRequest,
) -> Result<service::SubmitRenderResult> {
    let root = root_for(&state, &handle)?;
    let data_dir = app_data_dir(&app)?;
    let p = read_prefs(&app)?;
    let flag = Arc::new(AtomicBool::new(false));
    let key = format!("{}:{}", request.episode, request.shot_id);
    if let Ok(mut map) = cancels.0.lock() {
        map.insert(key.clone(), flag.clone());
    }
    let result = if matches!(request.backend.as_str(), "http_worker") {
        service::submit_render(&root, &p, Some(&data_dir), request, Some(flag)).await
    } else {
        tauri::async_runtime::spawn_blocking(move || {
            tauri::async_runtime::block_on(service::submit_render(
                &root,
                &p,
                Some(&data_dir),
                request,
                Some(flag),
            ))
        })
        .await
        .map_err(|e| AppError::new("blender", e.to_string()))?
    };
    if let Ok(mut map) = cancels.0.lock() {
        map.remove(&key);
    }
    result
}

#[tauri::command]
fn cancel_render(
    cancels: State<'_, CancelRegistry>,
    episode: String,
    shot_id: String,
) -> Result<()> {
    let key = format!("{episode}:{shot_id}");
    if let Ok(map) = cancels.0.lock() {
        if let Some(flag) = map.get(&key) {
            flag.store(true, Ordering::Relaxed);
        }
    }
    Ok(())
}

#[tauri::command]
async fn poll_render(
    app: tauri::AppHandle,
    state: State<'_, Sessions>,
    handle: String,
    task_id: String,
) -> Result<db::RenderJobRecord> {
    let root = root_for(&state, &handle)?;
    let p = read_prefs(&app)?;
    render_worker_client::poll_render(&root, &p, &task_id).await
}

#[tauri::command]
fn import_rendered_video(
    state: State<Sessions>,
    handle: String,
    episode: String,
    shot_id: String,
    source: String,
    tier: String,
) -> Result<db::RenderJobRecord> {
    with_root(&state, &handle, |root| {
        service::import_rendered_video(root, &episode, &shot_id, Path::new(source.trim()), &tier)
    })
}

#[tauri::command]
async fn mux_shot_dialogue(
    state: State<'_, Sessions>,
    handle: String,
    episode: String,
    shot_id: String,
    video_ref: Option<String>,
) -> Result<String> {
    let root = root_for(&state, &handle)?;
    tauri::async_runtime::spawn_blocking(move || {
        service::mux_shot_dialogue(&root, &episode, &shot_id, video_ref.as_deref())
    })
    .await
    .map_err(|e| AppError::new("ffmpeg", e.to_string()))?
}

#[tauri::command]
async fn merge_episode(
    state: State<'_, Sessions>,
    handle: String,
    episode: String,
    videos: Option<Vec<String>>,
    note: Option<String>,
    auto_mux: Option<bool>,
) -> Result<service::MergeEpisodeResult> {
    let root = root_for(&state, &handle)?;
    let note = note.unwrap_or_default();
    let mux = auto_mux.unwrap_or(true);
    tauri::async_runtime::spawn_blocking(move || {
        service::merge_episode(&root, &episode, videos.as_deref(), &note, mux)
    })
    .await
    .map_err(|e| AppError::new("ffmpeg", e.to_string()))?
}

#[tauri::command]
fn list_episode_render_jobs(
    state: State<Sessions>,
    handle: String,
    episode: String,
) -> Result<Vec<db::RenderJobRecord>> {
    with_root(&state, &handle, |root| {
        let (dir_name, _) = episodes::resolve_episode_dir(root, &episode)?;
        db::list_render_jobs_by_document(root, &episodes::document_rel_path(&dir_name))
    })
}

#[tauri::command]
fn list_all_render_jobs(
    state: State<Sessions>,
    handle: String,
    limit: Option<usize>,
) -> Result<Vec<db::RenderJobRecord>> {
    with_root(&state, &handle, |root| {
        db::list_all_render_jobs(root, limit.unwrap_or(200))
    })
}

#[tauri::command]
fn delete_render_job(
    state: State<Sessions>,
    handle: String,
    document: String,
    shot_id: String,
    task_id: String,
) -> Result<()> {
    with_root(&state, &handle, |root| {
        let _ = db::delete_render_job(root, &document, &shot_id, &task_id)?;
        Ok(())
    })
}

#[tauri::command]
fn list_all_tts_jobs(
    state: State<Sessions>,
    handle: String,
    limit: Option<usize>,
) -> Result<Vec<db::TtsJobRecord>> {
    with_root(&state, &handle, |root| {
        db::list_all_tts_jobs(root, limit.unwrap_or(200))
    })
}

#[tauri::command]
fn delete_tts_job(state: State<Sessions>, handle: String, task_id: String) -> Result<()> {
    with_root(&state, &handle, |root| {
        let _ = db::delete_tts_job(root, &task_id)?;
        Ok(())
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
        .manage(CancelRegistry::default())
        .invoke_handler(tauri::generate_handler![
            inspect_directory,
            open_project,
            close_project,
            create_project,
            scan_project,
            project_fingerprint,
            list_shared_assets,
            read_assets_catalog,
            upsert_asset,
            delete_asset,
            read_document,
            save_document,
            list_episodes,
            init_episode,
            load_episode,
            save_manifest,
            upsert_shot,
            delete_shot,
            resolve_media,
            open_media,
            replace_shared_asset,
            copy_shared_asset,
            reveal_shared_asset,
            open_in_blender,
            replace_project_media,
            copy_project_media,
            reveal_project_media,
            get_preferences,
            remove_recent,
            rename_recent,
            default_voice_directory,
            cli_executable_path,
            open_directory,
            open_in_terminal,
            detect_blender,
            get_api_settings,
            get_model_catalog,
            get_provider_authorization,
            save_studio_settings,
            check_provider_balance,
            synthesize_shot_tts,
            synthesize_episode_tts,
            import_line_audio,
            submit_render,
            cancel_render,
            poll_render,
            import_rendered_video,
            mux_shot_dialogue,
            merge_episode,
            list_episode_render_jobs,
            list_all_render_jobs,
            delete_render_job,
            list_all_tts_jobs,
            delete_tts_job,
            trim_media,
            export_video_frame,
            export_video_tail_frame,
        ])
        .run(tauri::generate_context!())
        .expect("Unable to start DramaCraft");
}

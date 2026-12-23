use crate::templates;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
    time::UNIX_EPOCH,
};
use uuid::Uuid;
use walkdir::WalkDir;

pub const PROJECT_FORMAT_VERSION: u32 = 3;
pub const PROJECT_LAYOUT: &str = "blender-tts-v3";
pub const SHARED_ASSETS_DIR: &str = "公共素材";
pub const SHARED_ASSET_SUBDIRS: [&str; 6] = ["角色", "场景", "道具", "动作", "贴图", "音色"];
pub const RAW_SCRIPT_DIR: &str = "原始剧本";
pub const EPISODES_DIR: &str = "episodes";

pub type Result<T> = std::result::Result<T, AppError>;

#[derive(Debug, Serialize)]
pub struct AppError {
    pub code: String,
    pub message: String,
}

impl AppError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        Self::new("io", e.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        Self::new("metadata", e.to_string())
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectLibraries {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub characters: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub voices: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDefaults {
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
}

fn default_fps() -> u32 {
    24
}

fn default_aspect_ratio() -> String {
    "16:9".into()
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

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectMeta {
    pub id: String,
    pub name: String,
    pub format_version: u32,
    pub layout: String,
    #[serde(default)]
    pub libraries: ProjectLibraries,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defaults: Option<ProjectDefaults>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub path: String,
    pub name: String,
}

#[derive(Serialize)]
pub struct Scan {
    pub documents: Vec<Document>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub text: String,
    pub hash: String,
    pub readonly: bool,
}

#[derive(Serialize)]
pub struct Candidate {
    pub name: String,
    pub path: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Media {
    pub reference: String,
    pub path: Option<String>,
    pub exists: bool,
    pub kind: String,
    pub revision: Option<String>,
}

pub fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn is_markdown(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("md"))
}

pub fn is_editable_text(path: &Path) -> bool {
    path.extension().is_some_and(|e| {
        e.eq_ignore_ascii_case("md")
            || e.eq_ignore_ascii_case("json")
            || e.eq_ignore_ascii_case("txt")
            || e.eq_ignore_ascii_case("csv")
            || e.eq_ignore_ascii_case("py")
    })
}

pub(crate) fn ignored(name: &str) -> bool {
    name.starts_with('.') || matches!(name, "node_modules" | "target" | "dist")
}

pub fn canonical_directory(path: &Path) -> Result<PathBuf> {
    let root = fs::canonicalize(path)?;
    if !root.is_dir() {
        return Err(AppError::new("path", "请选择文件夹"));
    }
    Ok(root)
}

pub fn discover_project_root(start: &Path) -> Result<PathBuf> {
    let mut current = canonical_directory(start)?;
    loop {
        if current.join(".drama-craft").join("project.json").is_file() {
            return Ok(current);
        }
        let Some(parent) = current.parent() else {
            return Err(AppError::new(
                "project",
                "当前目录及上级目录未找到 .drama-craft/project.json，请使用 --project 指定项目路径",
            ));
        };
        current = parent.to_path_buf();
    }
}

pub fn validate_name(name: &str) -> Result<()> {
    let stem = name.split('.').next().unwrap_or("").to_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && matches!(stem.as_bytes()[3], b'1'..=b'9'));
    if name.is_empty()
        || name.len() > 240
        || name.ends_with([' ', '.'])
        || name
            .chars()
            .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
        || reserved
        || name == "."
        || name == ".."
    {
        return Err(AppError::new(
            "name",
            "名称包含 Windows 不支持的字符或保留名称",
        ));
    }
    Ok(())
}

/// Validate a normal project-relative path (no `..`, no root prefix, no hidden segments, no symlinks).
pub fn safe_relative_path(
    root: &Path,
    relative: &str,
    existing: bool,
    allow_dir: bool,
) -> Result<PathBuf> {
    let rel = Path::new(relative);
    if rel.as_os_str().is_empty() || rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(AppError::new("path", "路径必须是项目内的规范相对路径"));
    }
    for part in rel.components() {
        let name = part.as_os_str().to_string_lossy();
        validate_name(&name)?;
        if ignored(&name) {
            return Err(AppError::new("path", "不能访问隐藏或应用管理目录"));
        }
    }
    let mut current = root.to_path_buf();
    for part in rel.components() {
        current.push(part.as_os_str());
        if let Ok(meta) = fs::symlink_metadata(&current) {
            if meta.file_type().is_symlink() {
                return Err(AppError::new("path", "不能访问符号链接文件或目录"));
            }
        }
    }
    let target = root.join(rel);
    if existing {
        let canonical = fs::canonicalize(&target)?;
        if !canonical.starts_with(root) {
            return Err(AppError::new("path", "路径超出项目目录"));
        }
        if !allow_dir && !canonical.is_file() {
            return Err(AppError::new("path", "无效文件路径"));
        }
        if allow_dir && !canonical.is_dir() && !canonical.is_file() {
            return Err(AppError::new("path", "无效路径"));
        }
    } else if let Some(parent) = target.parent() {
        if parent.exists() {
            let canonical_parent = fs::canonicalize(parent)?;
            if !canonical_parent.starts_with(root) {
                return Err(AppError::new("path", "路径超出项目目录"));
            }
        }
    }
    Ok(target)
}

pub fn document_path(root: &Path, relative: &str, existing: bool) -> Result<PathBuf> {
    let path = safe_relative_path(root, relative, existing, false)?;
    if !is_markdown(&path) {
        return Err(AppError::new("path", "仅支持 Markdown 文档"));
    }
    Ok(path)
}

pub fn text_file_path(root: &Path, relative: &str, existing: bool) -> Result<PathBuf> {
    let path = safe_relative_path(root, relative, existing, false)?;
    if !is_editable_text(&path) {
        return Err(AppError::new(
            "path",
            "仅支持 Markdown、JSON、TXT、CSV 或 Python 文档",
        ));
    }
    Ok(path)
}

/// Strictly validate a path inside `公共素材/`, rejecting traversal and symlink escapes.
pub fn safe_shared_asset_path(root: &Path, relative_path: &str, existing: bool) -> Result<PathBuf> {
    let normalized = relative_path.trim().replace('\\', "/");
    if normalized.is_empty()
        || !normalized.starts_with(&format!("{SHARED_ASSETS_DIR}/"))
        || normalized
            .split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(AppError::new(
            "media",
            "只能操作项目 公共素材/ 目录内的文件",
        ));
    }
    safe_relative_path(root, &normalized, existing, false)
}

pub fn scan(root: &Path) -> Result<Scan> {
    let mut documents = Vec::new();
    let mut warnings = Vec::new();
    for entry in WalkDir::new(root)
        .max_depth(1)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !ignored(&e.file_name().to_string_lossy()))
    {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                warnings.push(e.to_string());
                continue;
            }
        };
        if entry.file_type().is_symlink() || !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_markdown(entry.path()) || name.eq_ignore_ascii_case("assets.json") {
            documents.push(Document {
                path: name.clone(),
                name,
            });
        }
    }
    documents.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(Scan {
        documents,
        warnings,
    })
}

pub fn candidates(root: &Path) -> Result<Vec<Candidate>> {
    let mut result = Vec::new();
    for item in fs::read_dir(root)? {
        let item = item?;
        if !item.file_type()?.is_dir() || ignored(&item.file_name().to_string_lossy()) {
            continue;
        }
        let path = item.path();
        if path.join(".drama-craft").join("project.json").is_file() {
            result.push(Candidate {
                name: item.file_name().to_string_lossy().into_owned(),
                path: path.to_string_lossy().into_owned(),
            });
        }
    }
    result.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(result)
}

pub fn is_project_dir(root: &Path) -> bool {
    root.join(".drama-craft").join("project.json").is_file()
}

pub fn atomic_write(path: &Path, bytes: &[u8], new_only: bool) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| AppError::new("path", "缺少父目录"))?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    if new_only {
        temp.persist_noclobber(path)
            .map_err(|e| AppError::from(e.error))?;
    } else {
        temp.persist(path).map_err(|e| AppError::from(e.error))?;
    }
    Ok(())
}

pub fn read_document(root: &Path, relative: &str) -> Result<Snapshot> {
    let path = text_file_path(root, relative, true)?;
    let bytes = fs::read(&path)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| {
        AppError::new(
            "encoding",
            "文件不是 UTF-8，未做任何修改；请先转换为 UTF-8 编码",
        )
    })?;
    Ok(Snapshot {
        text: text.trim_start_matches('\u{feff}').replace("\r\n", "\n"),
        hash: hash(&bytes),
        readonly: fs::metadata(path)?.permissions().readonly(),
    })
}

pub fn save_document(
    root: &Path,
    relative: &str,
    text: &str,
    expected_hash: &str,
) -> Result<Snapshot> {
    let path = text_file_path(root, relative, false)?;
    let original = fs::read(&path).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            AppError::new("conflict", "文件已被删除或移动，请另存编辑内容")
        } else {
            e.into()
        }
    })?;
    if hash(&original) != expected_hash {
        return Err(AppError::new(
            "conflict",
            "磁盘文件已改变，请先复制编辑内容备份，再重新读取磁盘版本",
        ));
    }
    if fs::metadata(&path)?.permissions().readonly() {
        return Err(AppError::new("readonly", "文档为只读，未保存"));
    }
    let old =
        std::str::from_utf8(&original).map_err(|_| AppError::new("encoding", "文件不是 UTF-8"))?;
    let mut output = text.replace("\r\n", "\n");
    if old.contains("\r\n") {
        output = output.replace('\n', "\r\n");
    }
    if old.starts_with('\u{feff}') {
        output.insert(0, '\u{feff}');
    }
    atomic_write(&path, output.as_bytes(), false)?;
    read_document(root, relative)
}

pub fn create_document(root: &Path, relative: &str, text: &str) -> Result<Snapshot> {
    let path = text_file_path(root, relative, false)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    atomic_write(&path, text.replace("\r\n", "\n").as_bytes(), true)?;
    read_document(root, relative)
}

fn metadata_paths(root: &Path) -> Result<(PathBuf, PathBuf)> {
    let dir = root.join(".drama-craft");
    if fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(AppError::new("path", "项目元数据目录不能是链接"));
    }
    let file = dir.join("project.json");
    if fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(AppError::new("path", "项目元数据文件不能是链接"));
    }
    Ok((dir, file))
}

fn has_extension(path: &Path, allowed: &[&str]) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| allowed.iter().any(|item| value.eq_ignore_ascii_case(item)))
}

pub fn regular_path(path: &Path) -> String {
    let value = path.to_string_lossy();
    #[cfg(windows)]
    {
        if let Some(rest) = value.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{rest}");
        }
        if let Some(rest) = value.strip_prefix(r"\\?\") {
            return rest.to_owned();
        }
    }
    value.into_owned()
}

pub fn load_project(root: &Path) -> Result<(ProjectMeta, Option<String>)> {
    let (_, file) = metadata_paths(root)?;
    if !file.exists() {
        return Err(AppError::new(
            "project",
            "该目录不是 DramaCraft v3 项目（缺少 .drama-craft/project.json）",
        ));
    }
    let metadata: ProjectMeta = serde_json::from_slice(&fs::read(file)?)?;
    if metadata.format_version != PROJECT_FORMAT_VERSION {
        return Err(AppError::new(
            "version",
            format!(
                "项目格式版本（v{}）与当前客户端（v{PROJECT_FORMAT_VERSION}，Blender + TTS 工作台）不匹配，请新建 v{PROJECT_FORMAT_VERSION} 项目",
                metadata.format_version
            ),
        ));
    }
    let mut warnings = Vec::new();
    if !metadata.libraries.voices.trim().is_empty()
        && !Path::new(metadata.libraries.voices.trim()).is_dir()
    {
        warnings
            .push("配置的声音目录在本机不存在，请使用项目内 公共素材/音色/ 或重新选择".to_owned());
    }
    if let Some(characters) = metadata.libraries.characters.as_deref() {
        if !characters.trim().is_empty() && !Path::new(characters.trim()).is_dir() {
            warnings.push("配置的角色目录在本机不存在，已忽略".to_owned());
        }
    }
    let warning = (!warnings.is_empty()).then(|| warnings.join("；"));
    Ok((metadata, warning))
}

pub fn save_project_meta(root: &Path, metadata: &ProjectMeta) -> Result<ProjectMeta> {
    let (dir, file) = metadata_paths(root)?;
    fs::create_dir_all(&dir)?;
    atomic_write(&file, &serde_json::to_vec_pretty(metadata)?, false)?;
    Ok(metadata.clone())
}

pub fn update_project_defaults(
    root: &Path,
    defaults: Option<ProjectDefaults>,
) -> Result<ProjectMeta> {
    let (mut meta, _) = load_project(root)?;
    meta.defaults = defaults;
    save_project_meta(root, &meta)
}

pub fn rename_project(root: &Path, name: &str, rename_folder: bool) -> Result<PathBuf> {
    validate_name(name)?;
    if ignored(name) {
        return Err(AppError::new("name", "请选择非隐藏项目名称"));
    }
    let root = fs::canonicalize(root)?;
    let destination = root
        .parent()
        .ok_or_else(|| AppError::new("rename", "项目目录没有可用的父目录"))?
        .join(name);
    if rename_folder && destination.exists() {
        return Err(AppError::new("rename", "目标文件夹已存在"));
    }
    let (mut metadata, _) = load_project(&root)?;
    metadata.name = name.to_owned();
    save_project_meta(&root, &metadata)?;
    if !rename_folder {
        return Ok(root);
    }
    fs::rename(&root, &destination)?;
    Ok(destination)
}

fn scan_voice_catalog(voice_dir: &Path) -> Vec<String> {
    let Ok(dir) = fs::canonicalize(voice_dir) else {
        return Vec::new();
    };
    let mut files: Vec<String> = WalkDir::new(&dir)
        .follow_links(false)
        .max_depth(2)
        .into_iter()
        .filter_map(std::result::Result::ok)
        .filter(|e| {
            e.file_type().is_file()
                && has_extension(e.path(), &["mp3", "wav", "flac", "ogg", "m4a"])
        })
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    files
}

fn optional_dir_string(path: Option<&Path>) -> Result<Option<String>> {
    let Some(raw) = path else {
        return Ok(None);
    };
    if raw.as_os_str().is_empty() {
        return Ok(None);
    }
    let canonical = canonical_directory(raw)?;
    Ok(Some(regular_path(&canonical)))
}

pub fn create_project(
    parent: &Path,
    name: &str,
    character_source: Option<&Path>,
    voice_source: Option<&Path>,
    data_dir: Option<&Path>,
) -> Result<PathBuf> {
    validate_name(name)?;
    if ignored(name) {
        return Err(AppError::new("name", "请选择非隐藏项目名称"));
    }
    let characters = optional_dir_string(character_source)?;
    let voices = optional_dir_string(voice_source)?;
    let root = canonical_directory(parent)?.join(name);
    fs::create_dir(&root)?;
    let root = fs::canonicalize(root)?;

    let (meta_dir, meta_file) = metadata_paths(&root)?;
    fs::create_dir_all(&meta_dir)?;
    fs::create_dir_all(root.join(RAW_SCRIPT_DIR))?;
    fs::create_dir_all(root.join(EPISODES_DIR))?;
    for sub in SHARED_ASSET_SUBDIRS {
        fs::create_dir_all(root.join(SHARED_ASSETS_DIR).join(sub))?;
    }

    let metadata = ProjectMeta {
        id: Uuid::new_v4().to_string(),
        name: name.to_owned(),
        format_version: PROJECT_FORMAT_VERSION,
        layout: PROJECT_LAYOUT.into(),
        libraries: ProjectLibraries {
            characters: characters.clone(),
            voices: voices.clone().unwrap_or_default(),
        },
        defaults: Some(ProjectDefaults {
            fps: default_fps(),
            aspect_ratio: default_aspect_ratio(),
            preview_width: default_preview_width(),
            preview_height: default_preview_height(),
            final_width: default_final_width(),
            final_height: default_final_height(),
        }),
    };
    atomic_write(&meta_file, &serde_json::to_vec_pretty(&metadata)?, true)?;

    create_document(
        &root,
        "剧本大纲.md",
        &templates::render_outline(data_dir, name),
    )?;
    create_document(
        &root,
        "全剧人物与对白.md",
        &templates::render_characters(data_dir, name),
    )?;
    let voice_catalog = voice_source
        .filter(|p| !p.as_os_str().is_empty())
        .map(scan_voice_catalog)
        .unwrap_or_default();
    let agents_content = templates::render_agents(
        data_dir,
        name,
        characters.as_deref(),
        voices.as_deref(),
        &voice_catalog,
    );
    create_document(&root, "AGENTS.md", &agents_content)?;
    atomic_write(
        &root.join("assets.json"),
        b"{\n  \"schemaVersion\": 3,\n  \"assets\": []\n}\n",
        true,
    )?;
    Ok(root)
}

pub fn media_kind(path: &Path) -> Option<&'static str> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" => Some("image"),
        "mp3" | "wav" | "flac" | "ogg" | "m4a" => Some("audio"),
        "mp4" | "webm" | "mov" => Some("video"),
        _ => None,
    }
}

pub fn asset_kind(path: &Path) -> &'static str {
    if let Some(kind) = media_kind(path) {
        return kind;
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "blend" | "glb" | "gltf" | "fbx" | "obj" => "model",
        "bvh" => "motion",
        "py" => "script",
        "md" | "txt" | "json" | "csv" | "srt" | "ass" | "sh" | "bat" => "text",
        _ => "other",
    }
}

/// Resolve a media reference relative to `document`'s folder first, then project root
/// (for shared assets such as `公共素材/角色/秦墨.png`). Absolute paths are allowed
/// strictly for read-only references (e.g., an external voice directory).
pub fn resolve_media(root: &Path, document: &str, reference: &str) -> Result<Media> {
    let doc_parent = if document.trim().is_empty() {
        root.to_path_buf()
    } else {
        let doc = text_file_path(root, document, true)?;
        doc.parent().unwrap_or(root).to_path_buf()
    };
    let value = reference
        .trim()
        .trim_start_matches('<')
        .trim_end_matches('>');
    let path = Path::new(value);
    let kind =
        media_kind(path).ok_or_else(|| AppError::new("media", "仅可读取本地图片、音频和视频"))?;
    if value.contains("://") || value.starts_with("\\\\") || value.starts_with("//") {
        return Err(AppError::new("media", "不支持远程或网络共享素材"));
    }
    let resolved = if path.is_absolute() {
        fs::canonicalize(path).ok().filter(|p| p.is_file())
    } else {
        if path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
        {
            return Err(AppError::new(
                "path",
                "项目内素材路径不能包含 ..，共享素材请直接写 公共素材/...",
            ));
        }
        let in_doc = doc_parent.join(path);
        let candidate = if in_doc.exists() {
            in_doc
        } else {
            root.join(path)
        };
        if fs::symlink_metadata(&candidate).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(AppError::new("path", "不读取链接文件"));
        }
        fs::canonicalize(&candidate)
            .ok()
            .filter(|p| p.is_file() && p.starts_with(root))
    };
    Ok(Media {
        reference: reference.into(),
        exists: resolved.is_some(),
        revision: resolved.as_ref().and_then(|p| media_revision(p)),
        path: resolved.map(|p| regular_path(&p)),
        kind: kind.into(),
    })
}

pub(crate) fn media_revision(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    let elapsed = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(format!("{}-{}", elapsed.as_millis(), meta.len()))
}

fn displaced_sibling(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("file");
    path.with_file_name(format!(".~dc-replacing-{}-{name}", Uuid::new_v4().simple()))
}

pub(crate) fn replace_file_from(path: &Path, source: &Path) -> Result<()> {
    if source == path {
        return Ok(());
    }
    if !source.is_file() {
        return Err(AppError::new("io", "目标结果文件未生成"));
    }
    if !path.exists() {
        return persist_as(source, path);
    }
    let displaced = displaced_sibling(path);
    if fs::rename(path, &displaced).is_ok() {
        let written = persist_as(source, path);
        if written.is_ok() {
            let _ = fs::remove_file(&displaced);
        } else {
            let _ = fs::rename(&displaced, path);
        }
        return written;
    }
    overwrite_in_place_from(path, source)?;
    let _ = fs::remove_file(source);
    Ok(())
}

fn persist_as(source: &Path, dest: &Path) -> Result<()> {
    match fs::rename(source, dest) {
        Ok(()) => Ok(()),
        Err(_) => {
            fs::copy(source, dest)?;
            fs::remove_file(source)?;
            Ok(())
        }
    }
}

fn overwrite_in_place_from(path: &Path, source: &Path) -> Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).truncate(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(0x00000007);
    }
    let mut dest = options.open(path)?;
    let mut src = fs::File::open(source)?;
    io::copy(&mut src, &mut dest)?;
    dest.sync_all()?;
    Ok(())
}

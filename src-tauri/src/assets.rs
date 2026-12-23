use crate::storage::{self, AppError, Result, SHARED_ASSETS_DIR};
use chrono::{Local, SecondsFormat};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};
use walkdir::WalkDir;

pub const ASSETS_SCHEMA_VERSION: u32 = 3;
pub const ASSETS_FILE: &str = "assets.json";

fn default_schema_version() -> u32 {
    ASSETS_SCHEMA_VERSION
}

fn default_speed() -> f64 {
    1.0
}

fn default_scale() -> [f64; 3] {
    [1.0, 1.0, 1.0]
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetVoiceConfig {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ref_path: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub route_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub voice_id: String,
    #[serde(default = "default_speed")]
    pub speed: f64,
    #[serde(default)]
    pub pitch: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetRigConfig {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub armature: String,
    /// `"shape_key"` or `"jaw_bone"`
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mouth_control: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mouth_target: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub eye_blink_target: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collections: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetEntry {
    pub id: String,
    /// `"character" | "scene" | "prop" | "motion" | "texture" | "voice"`
    #[serde(rename = "type")]
    pub asset_type: String,
    pub name: String,
    pub file: String,
    #[serde(default)]
    pub format: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turnaround: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<AssetVoiceConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rig: Option<AssetRigConfig>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cameras: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub action_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_count: Option<u32>,
    #[serde(default = "default_scale")]
    pub default_scale: [f64; 3],
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetCatalog {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub assets: Vec<AssetEntry>,
}

impl Default for AssetCatalog {
    fn default() -> Self {
        Self {
            schema_version: ASSETS_SCHEMA_VERSION,
            assets: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedAssetFile {
    pub name: String,
    pub category: String,
    pub relative_path: String,
    pub kind: String,
    pub extension: String,
    pub size: u64,
    pub modified_at: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetDependencyReport {
    pub asset_id: String,
    pub missing_file: bool,
    pub missing_dependencies: Vec<String>,
}

pub fn read_assets(root: &Path) -> Result<AssetCatalog> {
    let path = root.join(ASSETS_FILE);
    if !path.is_file() {
        return Ok(AssetCatalog::default());
    }
    let bytes = fs::read(path)?;
    let mut catalog: AssetCatalog = serde_json::from_slice(&bytes)
        .map_err(|e| AppError::new("assets", format!("assets.json 格式无效：{e}")))?;
    catalog.schema_version = ASSETS_SCHEMA_VERSION;
    Ok(catalog)
}

fn validate_asset_entry(entry: &mut AssetEntry) -> Result<()> {
    entry.id = entry.id.trim().to_owned();
    entry.name = entry.name.trim().to_owned();
    entry.asset_type = entry.asset_type.trim().to_ascii_lowercase();
    entry.file = entry.file.trim().replace('\\', "/");
    if entry.id.is_empty() {
        return Err(AppError::new("assets", "资产 id 不能为空"));
    }
    if entry.name.is_empty() {
        return Err(AppError::new("assets", "资产名称不能为空"));
    }
    if !matches!(
        entry.asset_type.as_str(),
        "character" | "scene" | "prop" | "motion" | "texture" | "voice"
    ) {
        return Err(AppError::new(
            "assets",
            format!(
                "不支持的资产类型：{}（可选 character / scene / prop / motion / texture / voice）",
                entry.asset_type
            ),
        ));
    }
    if let Some(turnaround) = entry.turnaround.as_mut() {
        let norm = turnaround.trim().replace('\\', "/");
        if norm.is_empty() {
            entry.turnaround = None;
        } else if Path::new(&norm).is_absolute() || norm.split('/').any(|s| s == "..") {
            return Err(AppError::new("assets", "三视图路径必须是项目内相对路径"));
        } else {
            *turnaround = norm;
        }
    }
    if entry.file.is_empty() && entry.turnaround.is_none() {
        return Err(AppError::new(
            "assets",
            "资产至少需提供 3D 模型路径 file 或三视图路径 turnaround 之一",
        ));
    }
    if !entry.file.is_empty()
        && (Path::new(&entry.file).is_absolute() || entry.file.split('/').any(|s| s == ".."))
    {
        return Err(AppError::new(
            "assets",
            "资产 file 必须是项目内的规范相对路径（不允许绝对路径或 ..）",
        ));
    }
    if entry.format.trim().is_empty() && !entry.file.is_empty() {
        entry.format = Path::new(&entry.file)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
    } else {
        entry.format = entry.format.trim().to_ascii_lowercase();
    }
    if let Some(thumb) = entry.thumbnail.as_mut() {
        let norm = thumb.trim().replace('\\', "/");
        if norm.is_empty() {
            entry.thumbnail = None;
        } else if Path::new(&norm).is_absolute() || norm.split('/').any(|s| s == "..") {
            return Err(AppError::new("assets", "缩略图路径必须是项目内相对路径"));
        } else {
            *thumb = norm;
        }
    }
    Ok(())
}

pub fn write_assets(root: &Path, mut catalog: AssetCatalog) -> Result<AssetCatalog> {
    catalog.schema_version = ASSETS_SCHEMA_VERSION;
    for entry in &mut catalog.assets {
        validate_asset_entry(entry)?;
    }
    let path = storage::safe_relative_path(root, ASSETS_FILE, false, false)?;
    storage::atomic_write(&path, &serde_json::to_vec_pretty(&catalog)?, false)?;
    Ok(catalog)
}

pub fn upsert_asset(root: &Path, mut entry: AssetEntry) -> Result<AssetCatalog> {
    validate_asset_entry(&mut entry)?;
    let mut catalog = read_assets(root)?;
    if let Some(existing) = catalog.assets.iter_mut().find(|a| a.id == entry.id) {
        *existing = entry;
    } else {
        catalog.assets.push(entry);
    }
    write_assets(root, catalog)
}

pub fn delete_asset(root: &Path, id: &str) -> Result<AssetCatalog> {
    let trimmed = id.trim();
    let mut catalog = read_assets(root)?;
    catalog.assets.retain(|a| a.id != trimmed);
    write_assets(root, catalog)
}

pub fn find_asset<'a>(catalog: &'a AssetCatalog, id: &str) -> Option<&'a AssetEntry> {
    let trimmed = id.trim();
    catalog.assets.iter().find(|a| a.id == trimmed)
}

pub fn check_dependencies(root: &Path, entry: &AssetEntry) -> AssetDependencyReport {
    let missing_file = !entry.file.is_empty()
        && storage::safe_relative_path(root, &entry.file, true, false).is_err();
    let mut missing_dependencies = Vec::new();
    for dep in &entry.dependencies {
        if storage::safe_relative_path(root, dep, true, false).is_err() {
            missing_dependencies.push(dep.clone());
        }
    }
    AssetDependencyReport {
        asset_id: entry.id.clone(),
        missing_file,
        missing_dependencies,
    }
}

fn modified_iso(path: &Path) -> String {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .map(|t| chrono::DateTime::<Local>::from(t).to_rfc3339_opts(SecondsFormat::Secs, false))
        .unwrap_or_default()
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
        if name.starts_with('.') || is_blender_backup(&name) {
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
        let extension = entry
            .path()
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        items.push(SharedAssetFile {
            name,
            category,
            relative_path,
            kind: storage::asset_kind(entry.path()).into(),
            extension,
            size,
            modified_at: modified_iso(entry.path()),
        });
    }
    items.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok(items)
}

pub fn is_blender_backup(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if let Some(pos) = lower.rfind(".blend") {
        let suffix = &lower[pos + 6..];
        return !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit());
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn upserts_validates_and_scans_3d_shared_assets() {
        let dir = tempdir().unwrap();
        let root = storage::canonical_directory(dir.path()).unwrap();
        fs::create_dir_all(root.join("公共素材/角色")).unwrap();
        fs::write(root.join("公共素材/角色/秦墨.blend"), b"blend").unwrap();
        fs::write(root.join("公共素材/角色/秦墨.blend1"), b"backup").unwrap();

        let files = list_shared_assets(&root).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].kind, "model");
        assert_eq!(files[0].extension, "blend");

        let entry = AssetEntry {
            id: "CHAR_QINMO".into(),
            asset_type: "character".into(),
            name: "秦墨".into(),
            file: "公共素材/角色/秦墨.blend".into(),
            format: String::new(),
            turnaround: Some("公共素材/角色/秦墨.png".into()),
            thumbnail: None,
            voice: Some(AssetVoiceConfig {
                ref_path: "公共素材/音色/秦墨.wav".into(),
                speed: 1.0,
                ..Default::default()
            }),
            rig: Some(AssetRigConfig {
                armature: "Armature".into(),
                mouth_control: "shape_key".into(),
                mouth_target: "jaw_open".into(),
                ..Default::default()
            }),
            cameras: vec![],
            action_name: String::new(),
            frame_count: None,
            default_scale: [1.0, 1.0, 1.0],
            dependencies: vec!["公共素材/贴图/缺失贴图.png".into()],
            tags: vec!["主角".into()],
            notes: String::new(),
        };
        let cat = upsert_asset(&root, entry).unwrap();
        assert_eq!(cat.schema_version, 3);
        assert_eq!(cat.assets[0].format, "blend");

        let dep_report = check_dependencies(&root, &cat.assets[0]);
        assert!(!dep_report.missing_file);
        assert_eq!(
            dep_report.missing_dependencies,
            vec!["公共素材/贴图/缺失贴图.png"]
        );

        let bad = AssetEntry {
            id: "BAD".into(),
            asset_type: "prop".into(),
            name: "bad".into(),
            file: "../escape.glb".into(),
            format: String::new(),
            turnaround: None,
            thumbnail: None,
            voice: None,
            rig: None,
            cameras: vec![],
            action_name: String::new(),
            frame_count: None,
            default_scale: [1.0, 1.0, 1.0],
            dependencies: vec![],
            tags: vec![],
            notes: String::new(),
        };
        assert!(upsert_asset(&root, bad).is_err());

        // Turnaround-only character entry (before 3D model is generated/uploaded) is valid.
        let turnaround_only = AssetEntry {
            id: "CHAR_LINXI".into(),
            asset_type: "character".into(),
            name: "林汐".into(),
            file: String::new(),
            format: String::new(),
            turnaround: Some("公共素材/角色/林汐.jpg".into()),
            thumbnail: None,
            voice: None,
            rig: None,
            cameras: vec![],
            action_name: String::new(),
            frame_count: None,
            default_scale: [1.0, 1.0, 1.0],
            dependencies: vec![],
            tags: vec![],
            notes: String::new(),
        };
        let cat2 = upsert_asset(&root, turnaround_only).unwrap();
        assert_eq!(cat2.assets.len(), 2);
    }
}

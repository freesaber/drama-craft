use crate::{
    settings,
    storage::{self, AppError, Result},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
};

pub const APP_IDENTIFIER: &str = "io.dramacraft.desktop";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recent {
    pub name: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewProjectDirectories {
    pub parent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub character_directory: Option<String>,
    #[serde(default)]
    pub voice_directory: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    #[serde(default)]
    pub recent: Vec<Recent>,
    #[serde(default)]
    pub new_project_directories: Option<NewProjectDirectories>,
    #[serde(default)]
    pub api_configuration: settings::Configuration,
    #[serde(default)]
    pub provider_authorizations: HashMap<String, String>,
    #[serde(default)]
    pub blender: settings::BlenderConfig,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicPreferences {
    pub recent: Vec<Recent>,
    pub new_project_directories: Option<NewProjectDirectories>,
    pub data_dir: String,
    pub blender: settings::BlenderConfig,
}

pub fn default_data_dir() -> Result<PathBuf> {
    if let Ok(custom) = env::var("DRAMACRAFT_DATA_DIR") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return Ok(PathBuf::from(trimmed));
        }
    }
    let base = dirs::data_dir().ok_or_else(|| {
        AppError::new(
            "config",
            "无法定位系统应用数据目录，请设置 DRAMACRAFT_DATA_DIR",
        )
    })?;
    Ok(base.join(APP_IDENTIFIER))
}

pub fn prefs_path_in(data_dir: &Path) -> Result<PathBuf> {
    fs::create_dir_all(data_dir)?;
    Ok(data_dir.join("preferences.json"))
}

pub fn read_prefs_in(data_dir: &Path) -> Result<Preferences> {
    let path = data_dir.join("preferences.json");
    if !path.exists() {
        return Ok(Preferences::default());
    }
    let mut prefs: Preferences = serde_json::from_slice(&fs::read(path)?)?;
    prefs.blender = prefs.blender.normalize();
    Ok(prefs)
}

pub fn write_prefs_in(data_dir: &Path, prefs: &Preferences) -> Result<()> {
    let path = prefs_path_in(data_dir)?;
    storage::atomic_write(&path, &serde_json::to_vec_pretty(prefs)?, false)
}

pub fn public_preferences(prefs: &Preferences, data_dir: &Path) -> PublicPreferences {
    PublicPreferences {
        recent: prefs.recent.clone(),
        new_project_directories: prefs.new_project_directories.clone(),
        data_dir: storage::regular_path(data_dir),
        blender: prefs.blender.clone().normalize(),
    }
}

pub fn upsert_recent(
    recent: &mut Vec<Recent>,
    name: String,
    path: String,
    created_at: String,
    updated_at: String,
) {
    if let Some(item) = recent.iter_mut().find(|item| item.path == path) {
        item.name = name;
        item.updated_at = Some(updated_at);
        if item.created_at.is_none() {
            item.created_at = Some(created_at);
        }
        return;
    }
    recent.push(Recent {
        name,
        path,
        created_at: Some(created_at),
        updated_at: Some(updated_at),
    });
}

pub fn provider_authorization(prefs: &Preferences, id: &str) -> String {
    prefs
        .provider_authorizations
        .get(id)
        .cloned()
        .unwrap_or_default()
}

pub fn resolved_api_config(
    prefs: &Preferences,
) -> (settings::Configuration, HashMap<String, String>) {
    let mut cfg = prefs.api_configuration.clone();
    let mut tokens = prefs.provider_authorizations.clone();
    for prov in &mut cfg.providers {
        prov.has_authorization = tokens.get(&prov.id).is_some_and(|t| !t.trim().is_empty());
    }
    for profile in &mut cfg.profiles {
        profile.has_authorization = tokens
            .get(&profile.provider_id)
            .is_some_and(|t| !t.trim().is_empty());
    }
    tokens.retain(|id, _| cfg.providers.iter().any(|p| &p.id == id));
    (cfg, tokens)
}

pub fn update_provider_authorizations(
    prefs: &mut Preferences,
    config: &settings::Configuration,
    authorizations: HashMap<String, String>,
) -> Result<()> {
    for (id, value) in &authorizations {
        if !config.providers.iter().any(|provider| &provider.id == id) {
            return Err(AppError::new("config", "密钥没有对应的平台账号"));
        }
        reqwest::header::HeaderValue::from_str(value.trim())
            .map_err(|_| AppError::new("config", "Authorization 内容无效"))?;
    }
    for (id, value) in authorizations {
        if value.trim().is_empty() {
            prefs.provider_authorizations.remove(&id);
        } else {
            prefs
                .provider_authorizations
                .insert(id, value.trim().to_owned());
        }
    }
    prefs
        .provider_authorizations
        .retain(|id, _| config.providers.iter().any(|provider| &provider.id == id));
    Ok(())
}

pub fn find_provider<'a>(
    config: &'a settings::Configuration,
    selector: &str,
) -> Result<&'a settings::PlatformAccount> {
    let trimmed = selector.trim();
    config
        .providers
        .iter()
        .find(|p| p.id == trimmed)
        .or_else(|| {
            let matches: Vec<_> = config
                .providers
                .iter()
                .filter(|p| p.name.eq_ignore_ascii_case(trimmed))
                .collect();
            (matches.len() == 1).then_some(matches[0])
        })
        .ok_or_else(|| AppError::new("config", format!("未找到平台账号：{trimmed}")))
}

#[derive(Clone, Debug)]
pub struct ResolvedRoute {
    pub profile: settings::ApiProfile,
    pub authorization: String,
}

fn find_route<'a>(
    config: &'a settings::Configuration,
    modality: &str,
    selector: Option<&str>,
    default_id: &str,
) -> Result<&'a settings::ApiProfile> {
    if let Some(sel) = selector.map(str::trim).filter(|s| !s.is_empty()) {
        let found = config
            .profiles
            .iter()
            .find(|p| p.id == sel)
            .or_else(|| {
                let matches: Vec<_> = config
                    .profiles
                    .iter()
                    .filter(|p| p.name.eq_ignore_ascii_case(sel))
                    .collect();
                (matches.len() == 1).then_some(matches[0])
            })
            .ok_or_else(|| AppError::new("config", format!("未找到路由：{sel}")))?;
        if !found.modality.eq_ignore_ascii_case(modality) {
            return Err(AppError::new(
                "config",
                format!(
                    "路由「{}」类型为 {}，不能用于 {}",
                    found.name, found.modality, modality
                ),
            ));
        }
        return Ok(found);
    }
    config
        .profiles
        .iter()
        .find(|p| p.modality.eq_ignore_ascii_case(modality) && p.id == default_id)
        .or_else(|| {
            config
                .profiles
                .iter()
                .find(|p| p.modality.eq_ignore_ascii_case(modality) && p.is_executable())
        })
        .or_else(|| {
            config
                .profiles
                .iter()
                .find(|p| p.modality.eq_ignore_ascii_case(modality))
        })
        .ok_or_else(|| {
            let label = if modality == "tts" {
                "TTS 配音"
            } else {
                "云端渲染"
            };
            AppError::new("config", format!("尚未在「设置」中配置 {label} 路由"))
        })
}

pub fn resolve_tts_route(prefs: &Preferences, selector: Option<&str>) -> Result<ResolvedRoute> {
    let (cfg, tokens) = resolved_api_config(prefs);
    let profile = find_route(&cfg, "tts", selector, &cfg.default_tts_route_id)?;
    Ok(ResolvedRoute {
        authorization: tokens
            .get(&profile.provider_id)
            .cloned()
            .unwrap_or_default(),
        profile: profile.clone(),
    })
}

pub fn resolve_render_route(prefs: &Preferences, selector: Option<&str>) -> Result<ResolvedRoute> {
    let (cfg, tokens) = resolved_api_config(prefs);
    let profile = find_route(&cfg, "render", selector, &cfg.default_render_route_id)?;
    Ok(ResolvedRoute {
        authorization: tokens
            .get(&profile.provider_id)
            .cloned()
            .unwrap_or_default(),
        profile: profile.clone(),
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogRoute {
    pub id: String,
    pub name: String,
    pub modality: String,
    pub platform: String,
    pub platform_label: String,
    pub provider_id: String,
    pub provider_name: String,
    pub model: String,
    pub adapter_status: String,
    pub executable: bool,
    pub has_authorization: bool,
    pub is_default: bool,
    pub notes: String,
    pub tags: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelCatalog {
    pub providers: Vec<settings::PlatformAccount>,
    pub routes: Vec<CatalogRoute>,
    pub default_tts_route_id: String,
    pub default_render_route_id: String,
    pub blender: settings::BlenderConfig,
}

/// Secret-free catalog for Codex / Antigravity / desktop UI to inspect configured TTS & render routes.
pub fn model_catalog(prefs: &Preferences) -> ModelCatalog {
    let (cfg, _) = resolved_api_config(prefs);
    let provider_names: HashMap<&str, &str> = cfg
        .providers
        .iter()
        .map(|p| (p.id.as_str(), p.name.as_str()))
        .collect();
    let routes = cfg
        .profiles
        .iter()
        .map(|profile| {
            let is_default = (profile.is_tts() && cfg.default_tts_route_id == profile.id)
                || (profile.is_render() && cfg.default_render_route_id == profile.id);
            let adapter_status = profile.adapter_status();
            CatalogRoute {
                id: profile.id.clone(),
                name: profile.name.clone(),
                modality: profile.modality.clone(),
                platform: profile.platform_type.clone(),
                platform_label: settings::platform_label(&profile.platform_type).into(),
                provider_id: profile.provider_id.clone(),
                provider_name: provider_names
                    .get(profile.provider_id.as_str())
                    .copied()
                    .unwrap_or_default()
                    .to_owned(),
                model: profile.model.clone(),
                adapter_status: adapter_status.into(),
                executable: adapter_status == "ready",
                has_authorization: profile.has_authorization,
                is_default,
                notes: profile.notes.clone(),
                tags: profile.tags.clone(),
            }
        })
        .collect();
    ModelCatalog {
        providers: cfg.providers,
        routes,
        default_tts_route_id: cfg.default_tts_route_id,
        default_render_route_id: cfg.default_render_route_id,
        blender: prefs.blender.clone().normalize(),
    }
}

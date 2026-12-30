use crate::{
    audio, generation, settings,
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
    pub generation_base_url: String,
    #[serde(default)]
    pub generation_configuration: settings::Configuration,
    #[serde(default)]
    pub generation_authorizations: HashMap<String, String>,
    #[serde(default)]
    pub provider_authorizations: HashMap<String, String>,
    #[serde(default)]
    pub audio_configuration: audio::Configuration,
    #[serde(default)]
    pub audio_authorizations: HashMap<String, String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicPreferences {
    pub recent: Vec<Recent>,
    pub new_project_directories: Option<NewProjectDirectories>,
    pub data_dir: String,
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
    Ok(serde_json::from_slice(&fs::read(path)?)?)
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

pub fn audio_authorization(prefs: &Preferences, id: &str) -> String {
    prefs
        .audio_authorizations
        .get(id)
        .cloned()
        .unwrap_or_default()
}

pub fn resolved_generation_config(
    prefs: &Preferences,
) -> (settings::Configuration, HashMap<String, String>) {
    let mut base = prefs.generation_configuration.clone();
    if base.default_resolution.is_empty() {
        base.default_resolution = "480p横".into();
    }
    if base.profiles.is_empty() && !prefs.generation_base_url.is_empty() {
        base.active_profile_id = "legacy".into();
        base.profiles.push(settings::ApiProfile {
            id: "legacy".into(),
            name: "默认 API".into(),
            platform_type: "autodl".into(),
            model_families: vec!["h3".into()],
            submit_url: prefs.generation_base_url.clone(),
            ..Default::default()
        });
    }
    let (mut config, mut tokens) = settings::migrate_v1(
        &base,
        &prefs.generation_authorizations,
        &prefs.provider_authorizations,
    );
    // Seamlessly merge any legacy separate audio profiles into unified PlatformAccount + ApiProfile.
    for legacy_audio in &prefs.audio_configuration.profiles {
        if config.profiles.iter().any(|p| p.id == legacy_audio.id) {
            continue;
        }
        let platform = if legacy_audio.platform_type.trim().is_empty() {
            "autodl".to_owned()
        } else {
            legacy_audio.platform_type.trim().to_ascii_lowercase()
        };
        let token = prefs
            .audio_authorizations
            .get(&legacy_audio.id)
            .map(|s| s.trim().to_owned())
            .unwrap_or_default();
        let base_url = reqwest::Url::parse(legacy_audio.submit_url.trim())
            .ok()
            .map(|u| u.origin().ascii_serialization())
            .unwrap_or_else(|| "https://autodl.art".into());
        let provider_id = config
            .providers
            .iter()
            .find(|prov| {
                prov.platform.eq_ignore_ascii_case(&platform)
                    && prov.base_url.trim_end_matches('/') == base_url.trim_end_matches('/')
                    && (token.is_empty()
                        || tokens
                            .get(&prov.id)
                            .map(|t| t.trim() == token)
                            .unwrap_or(false))
            })
            .map(|prov| prov.id.clone())
            .unwrap_or_else(|| {
                use sha2::{Digest, Sha256};
                let digest = Sha256::digest(
                    format!("audio-provider:{platform}:{base_url}:{token}").as_bytes(),
                );
                let mut bytes = [0u8; 16];
                bytes.copy_from_slice(&digest[..16]);
                bytes[6] = (bytes[6] & 0x0f) | 0x40;
                bytes[8] = (bytes[8] & 0x3f) | 0x80;
                let id = uuid::Uuid::from_bytes(bytes).to_string();
                if !config.providers.iter().any(|p| p.id == id) {
                    config.providers.push(settings::PlatformAccount {
                        id: id.clone(),
                        name: format!("{}（原音频账号）", settings::platform_label(&platform)),
                        platform: platform.clone(),
                        billing_mode: String::new(),
                        base_url: base_url.clone(),
                        has_authorization: !token.is_empty(),
                        key_expires_at: String::new(),
                    });
                }
                if !token.is_empty() {
                    tokens.insert(id.clone(), token.clone());
                }
                id
            });
        let has_auth = tokens
            .get(&provider_id)
            .is_some_and(|t| !t.trim().is_empty());
        config.profiles.push(settings::ApiProfile {
            id: legacy_audio.id.clone(),
            name: legacy_audio.name.clone(),
            platform_type: platform,
            modality: "audio".into(),
            provider_id,
            submit_url: legacy_audio.submit_url.clone(),
            query_url: legacy_audio.query_url.clone(),
            has_authorization: has_auth,
            ..Default::default()
        });
        if config.policy.default_audio_route_id.is_empty()
            && prefs.audio_configuration.active_profile_id == legacy_audio.id
        {
            config.policy.default_audio_route_id = legacy_audio.id.clone();
        }
    }
    let video_ids = config
        .profiles
        .iter()
        .filter(|p| p.is_video())
        .map(|p| p.id.clone())
        .collect();
    let audio_ids = config
        .profiles
        .iter()
        .filter(|p| p.is_audio())
        .map(|p| p.id.clone())
        .collect();
    let fallback_audio = config
        .profiles
        .iter()
        .find(|p| p.is_audio())
        .map(|p| p.id.as_str())
        .unwrap_or("");
    config.policy.normalize(
        &video_ids,
        &config.active_profile_id,
        &audio_ids,
        fallback_audio,
    );
    (config, tokens)
}

pub fn effective_policy(
    config: &settings::Configuration,
    project_override: Option<&settings::GenerationPolicyOverride>,
    episode_override: Option<&settings::GenerationPolicyOverride>,
) -> settings::GenerationPolicy {
    let mut policy = config.policy.clone();
    if let Some(patch) = project_override {
        policy = policy.apply_override(patch);
    }
    if let Some(patch) = episode_override {
        policy = policy.apply_override(patch);
    }
    let video_ids = config
        .profiles
        .iter()
        .filter(|p| p.is_video())
        .map(|p| p.id.clone())
        .collect();
    let audio_ids = config
        .profiles
        .iter()
        .filter(|p| p.is_audio())
        .map(|p| p.id.clone())
        .collect();
    let fallback_audio = config
        .profiles
        .iter()
        .find(|p| p.is_audio())
        .map(|p| p.id.as_str())
        .unwrap_or("");
    policy.normalize(
        &video_ids,
        &config.active_profile_id,
        &audio_ids,
        fallback_audio,
    );
    policy
}

pub fn generation_settings_for_profile(
    provider_tokens: &HashMap<String, String>,
    profile: &settings::ApiProfile,
) -> generation::GenerationSettings {
    let resolutions = settings::parse_resolutions_list(&profile.resolutions);
    generation::GenerationSettings {
        profile_id: profile.id.clone(),
        provider_id: profile.provider_id.clone(),
        platform_type: profile.platform_type.clone(),
        submit_url: profile.submit_url.clone(),
        query_url: profile.query_url.clone(),
        upload_url: profile.upload_url.clone(),
        resolutions,
        model: profile.model.clone(),
        audio: profile.audio,
        watermark: profile.watermark,
        prompt_extend: profile.prompt_extend,
        authorization: provider_tokens
            .get(&profile.provider_id)
            .cloned()
            .unwrap_or_default(),
    }
}

/// Resolve a route by ID or case-insensitive display name (or fall back to policy primary / active).
/// Projects no longer lock to a single model family, so any configured route is eligible.
pub fn resolve_generation_settings(
    prefs: &Preferences,
    route_selector: Option<&str>,
    policy: Option<&settings::GenerationPolicy>,
) -> Result<(generation::GenerationSettings, settings::ApiProfile)> {
    let (config, provider_tokens) = resolved_generation_config(prefs);
    let profile = if let Some(selector) = route_selector.map(str::trim).filter(|s| !s.is_empty()) {
        let found = config
            .profiles
            .iter()
            .find(|profile| profile.id == selector)
            .or_else(|| {
                let matches: Vec<&settings::ApiProfile> = config
                    .profiles
                    .iter()
                    .filter(|profile| profile.name.eq_ignore_ascii_case(selector))
                    .collect();
                (matches.len() == 1).then_some(matches[0])
            })
            .ok_or_else(|| {
                AppError::new(
                    "config",
                    format!("未找到模型路由：{selector}（请先在客户端设置中配置或传精确路由 ID）"),
                )
            })?;
        if found.is_audio() {
            return Err(AppError::new(
                "config",
                format!("路由「{}」是音频模型，不能用于视频生成", found.name),
            ));
        }
        found
    } else {
        let primary = policy
            .map(|p| p.primary_route_id.as_str())
            .filter(|id| !id.is_empty())
            .unwrap_or(config.active_profile_id.as_str());
        config
            .profiles
            .iter()
            .find(|profile| profile.is_video() && profile.id == primary)
            .or_else(|| config.profiles.iter().find(|profile| profile.is_video()))
            .ok_or_else(|| {
                AppError::new(
                    "config",
                    "请先在「平台与模型设置」中配置平台账号和视频模型路由",
                )
            })?
    };
    Ok((
        generation_settings_for_profile(&provider_tokens, profile),
        profile.clone(),
    ))
}

pub fn resolve_audio_settings(
    prefs: &Preferences,
    route_selector: Option<&str>,
    policy: Option<&settings::GenerationPolicy>,
) -> Result<(audio::AudioSettings, settings::ApiProfile)> {
    let (config, provider_tokens) = resolved_generation_config(prefs);
    let profile = if let Some(selector) = route_selector.map(str::trim).filter(|s| !s.is_empty()) {
        let found = config
            .profiles
            .iter()
            .find(|profile| profile.id == selector)
            .or_else(|| {
                let matches: Vec<&settings::ApiProfile> = config
                    .profiles
                    .iter()
                    .filter(|profile| profile.name.eq_ignore_ascii_case(selector))
                    .collect();
                (matches.len() == 1).then_some(matches[0])
            })
            .ok_or_else(|| AppError::new("config", format!("未找到音频模型路由：{selector}")))?;
        if !found.is_audio() {
            return Err(AppError::new(
                "config",
                format!("路由「{}」是视频模型，不能用于音频生成", found.name),
            ));
        }
        found
    } else {
        let default_id = policy
            .map(|p| p.default_audio_route_id.as_str())
            .filter(|id| !id.is_empty())
            .unwrap_or(config.policy.default_audio_route_id.as_str());
        config
            .profiles
            .iter()
            .find(|profile| profile.is_audio() && profile.id == default_id)
            .or_else(|| config.profiles.iter().find(|profile| profile.is_audio()))
            .ok_or_else(|| {
                AppError::new(
                    "config",
                    "请先在「平台与模型设置」中添加音频模型路由（如 AutoDL indextts2-v1 或千问 qwen-audio-3.1-tts-flash）",
                )
            })?
    };
    if !matches!(
        profile.platform_type.to_ascii_lowercase().as_str(),
        "autodl" | "qianwen"
    ) {
        return Err(AppError::new(
            "unsupported",
            format!(
                "当前音频生成支持 AutoDL 与千问 AI 平台；{} 音频模型「{}」暂不支持直接生成",
                settings::platform_label(&profile.platform_type),
                profile.model
            ),
        ));
    }
    let submit_url = if profile.submit_url.trim().is_empty()
        && profile.platform_type.eq_ignore_ascii_case("qianwen")
    {
        let base = config
            .providers
            .iter()
            .find(|p| p.id == profile.provider_id)
            .map(|p| p.base_url.trim().trim_end_matches('/'))
            .filter(|s| !s.is_empty())
            .unwrap_or("https://maas.qianwenaiapi.com/api/v1");
        format!("{base}/services/aigc/multimodal-generation/generation")
    } else {
        profile.submit_url.clone()
    };
    Ok((
        audio::AudioSettings {
            profile_id: profile.id.clone(),
            platform_type: profile.platform_type.clone(),
            model: profile.model.clone(),
            submit_url,
            query_url: profile.query_url.clone(),
            authorization: provider_tokens
                .get(&profile.provider_id)
                .cloned()
                .unwrap_or_default(),
        },
        profile.clone(),
    ))
}

pub fn resolve_provider_for_task(
    prefs: &Preferences,
    profile_id: Option<&str>,
    provider_id: Option<&str>,
    submit_url: Option<&str>,
) -> Result<generation::GenerationSettings> {
    let (config, provider_tokens) = resolved_generation_config(prefs);
    let profile = profile_id
        .and_then(|id| config.profiles.iter().find(|p| p.id == id))
        .or_else(|| submit_url.and_then(|url| config.profiles.iter().find(|p| p.submit_url == url)))
        .or_else(|| {
            provider_id.and_then(|pid| config.profiles.iter().find(|p| p.provider_id == pid))
        })
        .ok_or_else(|| {
            AppError::new(
                "config",
                "未找到任务对应的模型路由，请在视频 API 设置中恢复",
            )
        })?;
    Ok(generation_settings_for_profile(&provider_tokens, profile))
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteCapabilities {
    pub duration_hint: String,
    pub supports_first_frame: bool,
    pub supports_multi_image: bool,
    pub supports_audio: bool,
    pub supports_seed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogRoute {
    pub id: String,
    pub name: String,
    pub modality: String,
    pub executable: bool,
    pub platform: String,
    pub platform_label: String,
    pub provider_id: String,
    pub provider_name: String,
    pub model: String,
    pub model_families: Vec<String>,
    pub resolutions: Vec<String>,
    pub has_authorization: bool,
    pub role: String,
    pub notes: String,
    pub tags: Vec<String>,
    pub capabilities: RouteCapabilities,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelCatalog {
    pub providers: Vec<settings::PlatformAccount>,
    pub routes: Vec<CatalogRoute>,
    pub policy: settings::GenerationPolicy,
    pub available_guides: Vec<String>,
}

pub fn route_capabilities(profile: &settings::ApiProfile) -> RouteCapabilities {
    match profile.platform_type.as_str() {
        "qianwen" => {
            let wan30 = generation::is_qianwen_wan30(&profile.model);
            RouteCapabilities {
                duration_hint: if wan30 {
                    "-1 或 2–30 秒".into()
                } else {
                    "-1 或 2–45 秒".into()
                },
                supports_first_frame: true,
                supports_multi_image: true,
                supports_audio: true,
                supports_seed: false,
            }
        }
        "xiaoyunque" => RouteCapabilities {
            duration_hint: "1–120 秒（具体上限以平台对应模型为准）".into(),
            supports_first_frame: true,
            supports_multi_image: true,
            supports_audio: true,
            supports_seed: false,
        },
        _ => RouteCapabilities {
            duration_hint: "1–15 秒".into(),
            supports_first_frame: true,
            supports_multi_image: true,
            supports_audio: true,
            supports_seed: true,
        },
    }
}

/// Build a secret-free catalog of configured providers, routes, and active policy.
pub fn model_catalog(
    prefs: &Preferences,
    project_override: Option<&settings::GenerationPolicyOverride>,
    episode_override: Option<&settings::GenerationPolicyOverride>,
) -> ModelCatalog {
    let (config, _) = resolved_generation_config(prefs);
    let policy = effective_policy(&config, project_override, episode_override);
    let provider_names: HashMap<&str, &str> = config
        .providers
        .iter()
        .map(|p| (p.id.as_str(), p.name.as_str()))
        .collect();
    let routes = config
        .profiles
        .iter()
        .map(|profile| {
            let role = if profile.is_audio() {
                if policy.default_audio_route_id == profile.id {
                    "default-audio".into()
                } else {
                    "available-audio".into()
                }
            } else if policy.primary_route_id == profile.id {
                "primary".into()
            } else if let Some(idx) = policy
                .fallback_route_ids
                .iter()
                .position(|id| id == &profile.id)
            {
                format!("fallback-{}", idx + 1)
            } else {
                "available".into()
            };
            let executable = profile.is_video()
                || matches!(
                    profile.platform_type.to_ascii_lowercase().as_str(),
                    "autodl" | "qianwen"
                );
            CatalogRoute {
                id: profile.id.clone(),
                name: profile.name.clone(),
                modality: if profile.is_audio() {
                    "audio".into()
                } else {
                    "video".into()
                },
                executable,
                platform: profile.platform_type.clone(),
                platform_label: settings::platform_label(&profile.platform_type).into(),
                provider_id: profile.provider_id.clone(),
                provider_name: provider_names
                    .get(profile.provider_id.as_str())
                    .copied()
                    .unwrap_or_default()
                    .to_owned(),
                model: profile.model.clone(),
                model_families: profile.model_families.clone(),
                resolutions: settings::parse_resolutions_list(&profile.resolutions),
                has_authorization: profile.has_authorization,
                role,
                notes: profile.notes.clone(),
                tags: profile.tags.clone(),
                capabilities: route_capabilities(profile),
            }
        })
        .collect();
    ModelCatalog {
        providers: config.providers,
        routes,
        policy,
        available_guides: crate::templates::available_guides()
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
    }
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

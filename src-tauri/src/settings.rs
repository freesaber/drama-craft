use crate::storage::{AppError, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

pub const VALID_MODEL_FAMILIES: [&str; 3] = ["h3", "wan", "seedance"];
pub const VALID_PLATFORMS: [&str; 3] = ["autodl", "qianwen", "xiaoyunque"];
pub const VALID_MODALITIES: [&str; 2] = ["video", "audio"];

fn default_platform_type() -> String {
    "autodl".into()
}

fn default_modality() -> String {
    "video".into()
}

fn default_true() -> bool {
    true
}

pub fn normalize_model_family(raw: &str) -> Result<String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "h3" => Ok("h3".into()),
        "wan" => Ok("wan".into()),
        "seedance" => Ok("seedance".into()),
        _ => Err(AppError::new(
            "config",
            "不支持的项目模型类型，请选择 H3、Wan 或 Seedance",
        )),
    }
}

pub fn model_family_label(family: &str) -> &'static str {
    match family.trim().to_ascii_lowercase().as_str() {
        "wan" => "Wan（HappyWan / Wan 3.0）",
        "seedance" => "Seedance（Seedance 2.0 / 2.5）",
        _ => "H3（MiniMax H3）",
    }
}

pub fn platform_label(platform: &str) -> &'static str {
    match platform.trim().to_ascii_lowercase().as_str() {
        "qianwen" => "千问 AI 平台",
        "xiaoyunque" => "小云雀",
        _ => "AutoDL",
    }
}

pub fn parse_happywan_resolution(raw: &str) -> Result<(&'static str, &'static str)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::new("input", "请填写 HappyWan 分辨率"));
    }
    let upper = trimmed.to_ascii_uppercase();
    let resolution = if upper.starts_with("1080P") {
        "1080P"
    } else if upper.starts_with("720P") {
        "720P"
    } else if upper.starts_with("480P") {
        "480P"
    } else {
        return Err(AppError::new(
            "input",
            format!("千问仅支持 480P、720P、1080P 分辨率：{trimmed}"),
        ));
    };
    let ratio = if let Some(inner) = trimmed
        .find(['(', '（'])
        .and_then(|start| {
            trimmed[start + 1..]
                .find([')', '）'])
                .map(|len| &trimmed[start + 1..start + 1 + len])
        })
        .or_else(|| trimmed.split_once('-').map(|(_, rest)| rest))
    {
        let normalized = inner.trim().to_ascii_lowercase();
        match normalized.as_str() {
            "adaptive" | "自适应" => "adaptive",
            "21:9" => "21:9",
            "16:9" => "16:9",
            "4:3" => "4:3",
            "1:1" => "1:1",
            "3:4" => "3:4",
            "9:16" => "9:16",
            _ => {
                return Err(AppError::new(
                    "input",
                    format!("千问宽高比不受支持：{trimmed}（可选 adaptive、21:9、16:9、4:3、1:1、3:4、9:16）"),
                ));
            }
        }
    } else if trimmed.contains('横') {
        "16:9"
    } else if trimmed.contains('竖') {
        "9:16"
    } else if trimmed.contains("自适应")
        || trimmed.eq_ignore_ascii_case("480P")
        || trimmed.eq_ignore_ascii_case("720P")
        || trimmed.eq_ignore_ascii_case("1080P")
    {
        "adaptive"
    } else {
        return Err(AppError::new(
            "input",
            format!("无法解析千问分辨率与宽高比：{trimmed}"),
        ));
    };
    Ok((resolution, ratio))
}

pub fn parse_xiaoyunque_resolution(raw: &str) -> Result<(&'static str, &'static str)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::new("input", "请填写小云雀分辨率"));
    }
    let lower = trimmed.to_ascii_lowercase();
    let resolution = if lower.starts_with("1080p") {
        "1080p"
    } else if lower.starts_with("720p") {
        "720p"
    } else if lower.starts_with("480p") {
        "480p"
    } else {
        return Err(AppError::new(
            "input",
            format!("小云雀仅支持 480p、720p、1080p 分辨率：{trimmed}"),
        ));
    };
    let ratio = if let Some(inner) = trimmed
        .find(['(', '（'])
        .and_then(|start| {
            trimmed[start + 1..]
                .find([')', '）'])
                .map(|len| &trimmed[start + 1..start + 1 + len])
        })
        .or_else(|| trimmed.split_once('-').map(|(_, rest)| rest))
    {
        match inner.trim().to_ascii_lowercase().as_str() {
            "16:9" => "16:9",
            "9:16" => "9:16",
            "4:3" => "4:3",
            "3:4" => "3:4",
            "1:1" => "1:1",
            _ => {
                return Err(AppError::new(
                    "input",
                    format!("小云雀宽高比不受支持：{trimmed}（可选 16:9、9:16、4:3、3:4、1:1）"),
                ));
            }
        }
    } else if trimmed.contains('横') || lower == "480p" || lower == "720p" || lower == "1080p" {
        "16:9"
    } else if trimmed.contains('竖') {
        "9:16"
    } else {
        return Err(AppError::new(
            "input",
            format!("无法解析小云雀分辨率与宽高比：{trimmed}"),
        ));
    };
    Ok((resolution, ratio))
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformAccount {
    pub id: String,
    pub name: String,
    #[serde(default = "default_platform_type")]
    pub platform: String,
    #[serde(default)]
    pub billing_mode: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub has_authorization: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub key_expires_at: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiProfile {
    pub id: String,
    pub name: String,
    #[serde(rename = "type", default = "default_platform_type")]
    pub platform_type: String,
    #[serde(default = "default_modality")]
    pub modality: String,
    #[serde(default)]
    pub provider_id: String,
    #[serde(default)]
    pub model_families: Vec<String>,
    #[serde(default, alias = "baseUrl")]
    pub submit_url: String,
    #[serde(default)]
    pub query_url: String,
    #[serde(default)]
    pub upload_url: String,
    #[serde(default)]
    pub resolutions: String,
    #[serde(default)]
    pub default_seed: String,
    #[serde(default)]
    pub model: String,
    #[serde(default = "default_true")]
    pub audio: bool,
    #[serde(default)]
    pub watermark: bool,
    #[serde(default)]
    pub prompt_extend: bool,
    #[serde(default)]
    pub has_authorization: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

impl ApiProfile {
    pub fn is_audio(&self) -> bool {
        self.modality.trim().eq_ignore_ascii_case("audio")
    }

    pub fn is_video(&self) -> bool {
        !self.is_audio()
    }

    pub fn supports_model(&self, model_family: &str) -> bool {
        if self.is_audio() {
            return false;
        }
        let key = model_family.trim().to_ascii_lowercase();
        self.model_families
            .iter()
            .any(|family| family.trim().eq_ignore_ascii_case(&key))
    }
}

impl Default for ApiProfile {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            platform_type: default_platform_type(),
            modality: default_modality(),
            provider_id: String::new(),
            model_families: Vec::new(),
            submit_url: String::new(),
            query_url: String::new(),
            upload_url: String::new(),
            resolutions: String::new(),
            default_seed: String::new(),
            model: String::new(),
            audio: true,
            watermark: false,
            prompt_extend: false,
            has_authorization: false,
            notes: String::new(),
            tags: Vec::new(),
        }
    }
}

fn default_draft_resolution() -> String {
    "480p横(16:9)".into()
}

fn default_final_resolution() -> String {
    "1080p横(16:9)".into()
}

fn default_max_draft_attempts() -> u32 {
    3
}

fn default_max_final_attempts() -> u32 {
    2
}

fn default_max_episode_jobs() -> u32 {
    60
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationPolicy {
    #[serde(default)]
    pub primary_route_id: String,
    #[serde(default)]
    pub fallback_route_ids: Vec<String>,
    #[serde(default)]
    pub default_audio_route_id: String,
    #[serde(default = "default_draft_resolution")]
    pub draft_resolution: String,
    #[serde(default = "default_final_resolution")]
    pub final_resolution: String,
    #[serde(default = "default_max_draft_attempts")]
    pub max_draft_attempts: u32,
    #[serde(default = "default_max_final_attempts")]
    pub max_final_attempts: u32,
    #[serde(default = "default_max_episode_jobs")]
    pub max_episode_jobs: u32,
    #[serde(default = "default_true")]
    pub require_script_approval: bool,
    #[serde(default = "default_true")]
    pub require_upscale_approval: bool,
}

impl Default for GenerationPolicy {
    fn default() -> Self {
        Self {
            primary_route_id: String::new(),
            fallback_route_ids: Vec::new(),
            default_audio_route_id: String::new(),
            draft_resolution: default_draft_resolution(),
            final_resolution: default_final_resolution(),
            max_draft_attempts: default_max_draft_attempts(),
            max_final_attempts: default_max_final_attempts(),
            max_episode_jobs: default_max_episode_jobs(),
            require_script_approval: true,
            require_upscale_approval: true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationPolicyOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_route_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_route_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_audio_route_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_resolution: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub final_resolution: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_draft_attempts: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_final_attempts: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_episode_jobs: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub require_script_approval: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub require_upscale_approval: Option<bool>,
}

impl GenerationPolicy {
    pub fn apply_override(&self, patch: &GenerationPolicyOverride) -> Self {
        let mut out = self.clone();
        if let Some(v) = &patch.primary_route_id {
            out.primary_route_id = v.trim().to_owned();
        }
        if let Some(v) = &patch.fallback_route_ids {
            out.fallback_route_ids = v
                .iter()
                .map(|item| item.trim().to_owned())
                .filter(|item| !item.is_empty())
                .collect();
        }
        if let Some(v) = &patch.default_audio_route_id {
            out.default_audio_route_id = v.trim().to_owned();
        }
        if let Some(v) = &patch.draft_resolution {
            if !v.trim().is_empty() {
                out.draft_resolution = v.trim().to_owned();
            }
        }
        if let Some(v) = &patch.final_resolution {
            if !v.trim().is_empty() {
                out.final_resolution = v.trim().to_owned();
            }
        }
        if let Some(v) = patch.max_draft_attempts {
            out.max_draft_attempts = v.clamp(1, 50);
        }
        if let Some(v) = patch.max_final_attempts {
            out.max_final_attempts = v.clamp(1, 50);
        }
        if let Some(v) = patch.max_episode_jobs {
            out.max_episode_jobs = v.clamp(1, 1000);
        }
        if let Some(v) = patch.require_script_approval {
            out.require_script_approval = v;
        }
        if let Some(v) = patch.require_upscale_approval {
            out.require_upscale_approval = v;
        }
        out
    }

    pub fn normalize(
        &mut self,
        valid_video_ids: &HashSet<String>,
        fallback_primary: &str,
        valid_audio_ids: &HashSet<String>,
        fallback_audio: &str,
    ) {
        self.primary_route_id = self.primary_route_id.trim().to_owned();
        if !self.primary_route_id.is_empty() && !valid_video_ids.contains(&self.primary_route_id) {
            self.primary_route_id.clear();
        }
        if self.primary_route_id.is_empty() && !fallback_primary.is_empty() {
            self.primary_route_id = fallback_primary.to_owned();
        }
        let mut seen = HashSet::new();
        if !self.primary_route_id.is_empty() {
            seen.insert(self.primary_route_id.clone());
        }
        self.fallback_route_ids.retain_mut(|id| {
            *id = id.trim().to_owned();
            !id.is_empty() && valid_video_ids.contains(id) && seen.insert(id.clone())
        });
        self.default_audio_route_id = self.default_audio_route_id.trim().to_owned();
        if !self.default_audio_route_id.is_empty()
            && !valid_audio_ids.contains(&self.default_audio_route_id)
        {
            self.default_audio_route_id.clear();
        }
        if self.default_audio_route_id.is_empty() && !fallback_audio.is_empty() {
            self.default_audio_route_id = fallback_audio.to_owned();
        }
        if self.draft_resolution.trim().is_empty() {
            self.draft_resolution = default_draft_resolution();
        } else {
            self.draft_resolution = self.draft_resolution.trim().to_owned();
        }
        if self.final_resolution.trim().is_empty() {
            self.final_resolution = default_final_resolution();
        } else {
            self.final_resolution = self.final_resolution.trim().to_owned();
        }
        self.max_draft_attempts = self.max_draft_attempts.clamp(1, 50);
        self.max_final_attempts = self.max_final_attempts.clamp(1, 50);
        self.max_episode_jobs = self.max_episode_jobs.clamp(1, 1000);
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Configuration {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub providers: Vec<PlatformAccount>,
    pub profiles: Vec<ApiProfile>,
    pub active_profile_id: String,
    #[serde(default)]
    pub active_profile_ids: HashMap<String, String>,
    #[serde(default = "default_resolution")]
    pub default_resolution: String,
    #[serde(default)]
    pub policy: GenerationPolicy,
}

fn default_resolution() -> String {
    "480p横".into()
}

fn validate_http_url(raw: &str, label: &str) -> Result<reqwest::Url> {
    let trimmed = raw.trim().trim_end_matches('/');
    let url = reqwest::Url::parse(trimmed)
        .map_err(|_| AppError::new("config", format!("{label}无效")))?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(AppError::new(
            "config",
            format!("请填写不含密钥、查询参数的 HTTP(S) {label}"),
        ));
    }
    Ok(url)
}

fn parse_resolutions_json(raw: &str) -> Result<Vec<String>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::new("config", "请填写 resolution JSON 列表"));
    }
    let value: serde_json::Value = serde_json::from_str(trimmed)
        .map_err(|_| AppError::new("config", "resolution 须为 JSON 字符串数组"))?;
    let Some(items) = value.as_array() else {
        return Err(AppError::new("config", "resolution 须为 JSON 字符串数组"));
    };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        let Some(text) = item.as_str().map(str::trim).filter(|v| !v.is_empty()) else {
            return Err(AppError::new(
                "config",
                "resolution 列表每一项须为非空字符串",
            ));
        };
        if seen.insert(text.to_owned()) {
            out.push(text.to_owned());
        }
    }
    if out.is_empty() {
        return Err(AppError::new("config", "resolution 列表不能为空"));
    }
    Ok(out)
}

fn migrate_legacy_endpoints(profile: &mut ApiProfile) {
    if profile.platform_type.trim().is_empty() {
        profile.platform_type = default_platform_type();
    }
    if profile.query_url.trim().is_empty() && !profile.submit_url.trim().is_empty() {
        if let Ok(url) = reqwest::Url::parse(profile.submit_url.trim()) {
            profile.query_url = format!(
                "{}/api/v1/comfyui/comfyui_workflow/result/{{task_id}}",
                url.origin().ascii_serialization()
            );
        }
    }
    if profile.resolutions.trim().is_empty() && !profile.submit_url.trim().is_empty() {
        let h3_803 = profile.submit_url.contains("minimax_h3_803");
        let resolutions = if h3_803 {
            serde_json::json!([
                "480p竖(480*864)",
                "768p竖(768*1376)",
                "1088p竖(1088*1920)",
                "1440p竖(1440*2560)",
                "480p横(864*480)",
                "768p横(1376*768)",
                "1088p横(1920*1088)",
                "1440p横(2560*1440)"
            ])
        } else {
            serde_json::json!(["480p横", "480p竖", "768p横", "768p竖", "960p横", "960p竖"])
        };
        profile.resolutions = serde_json::to_string_pretty(&resolutions).unwrap_or_default();
        if profile.default_seed.trim().is_empty() {
            let seed = if h3_803 {
                "803"
            } else if profile.submit_url.contains("minimax_h3_zm_u24") {
                "683072603085674"
            } else if profile
                .submit_url
                .contains("minimax_h3_image_audio_to_video_v2_15s")
            {
                "731242627237534"
            } else {
                "548628410878779"
            };
            profile.default_seed = seed.into();
        }
    }
}

fn deterministic_provider_uuid(seed: &str) -> String {
    let digest = Sha256::digest(seed.as_bytes());
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    uuid::Uuid::from_bytes(bytes).to_string()
}

fn infer_provider_endpoint(platform: &str, submit_url: &str) -> (String, String) {
    let trimmed = submit_url.trim();
    if let Ok(url) = reqwest::Url::parse(trimmed) {
        let origin = url.origin().ascii_serialization();
        if platform == "qianwen" {
            let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
            if host == "token-plan.maas.qianwenaiapi.com" {
                return (
                    "https://token-plan.maas.qianwenaiapi.com/api/v1".into(),
                    "token_plan".into(),
                );
            }
            if host == "maas.qianwenaiapi.com" {
                return ("https://maas.qianwenaiapi.com/api/v1".into(), "payg".into());
            }
            return (format!("{origin}/api/v1"), "custom".into());
        }
        return (origin, String::new());
    }
    match platform {
        "qianwen" => ("https://maas.qianwenaiapi.com/api/v1".into(), "payg".into()),
        "xiaoyunque" => ("https://xyq.jianying.com".into(), String::new()),
        _ => ("https://autodl.art".into(), String::new()),
    }
}

fn infer_model_families(platform: &str, model: &str) -> Vec<String> {
    match platform {
        "qianwen" => vec!["wan".into()],
        "xiaoyunque" => {
            let lower = model.trim().to_ascii_lowercase();
            if lower.starts_with("minimax") {
                vec!["h3".into()]
            } else if lower.starts_with("wan") {
                vec!["wan".into()]
            } else {
                vec!["seedance".into()]
            }
        }
        _ => vec!["h3".into()],
    }
}

fn default_provider_name(platform: &str, billing_mode: &str, index: usize) -> String {
    let base = match (platform, billing_mode) {
        ("qianwen", "token_plan") => "千问 Token Plan",
        ("qianwen", "payg") => "千问按量付费",
        ("qianwen", _) => "千问 AI 平台",
        ("xiaoyunque", _) => "小云雀",
        _ => "AutoDL",
    };
    if index <= 1 {
        base.into()
    } else {
        format!("{base} ({index})")
    }
}

/// Migrate v1 flat `ApiProfile` + per-profile tokens into the two-layer
/// (`PlatformAccount` + `ModelRoute`) v2 layout without losing credentials or IDs.
pub fn migrate_v1(
    config: &Configuration,
    legacy_tokens: &HashMap<String, String>,
    provider_tokens: &HashMap<String, String>,
) -> (Configuration, HashMap<String, String>) {
    let is_v2 = config.schema_version >= 2 || !config.providers.is_empty();
    let mut next = config.clone();
    if next.default_resolution.is_empty() {
        next.default_resolution = default_resolution();
    }
    if is_v2 {
        next.schema_version = 2;
        let mut next_tokens = provider_tokens.clone();
        for profile in &mut next.profiles {
            if profile.is_audio() {
                profile.model_families.clear();
            }
        }
        for provider in &mut next.providers {
            let has_token = next_tokens
                .get(&provider.id)
                .is_some_and(|v| !v.trim().is_empty());
            provider.has_authorization = has_token;
        }
        for profile in &mut next.profiles {
            let has_token = next_tokens
                .get(&profile.provider_id)
                .is_some_and(|v| !v.trim().is_empty());
            profile.has_authorization = has_token;
        }
        // Keep keys clean if empty entries crept in
        next_tokens.retain(|_, v| !v.trim().is_empty());
        return (next, next_tokens);
    }

    // Empty v1 configuration: simply upgrade version flag.
    if next.profiles.is_empty() {
        next.schema_version = 2;
        return (next, provider_tokens.clone());
    }

    let mut providers: Vec<PlatformAccount> = Vec::new();
    let mut next_tokens: HashMap<String, String> = provider_tokens.clone();
    let mut group_to_provider: HashMap<(String, String, String), String> = HashMap::new();
    let mut kind_counts: HashMap<(String, String), usize> = HashMap::new();

    for profile in &mut next.profiles {
        let mut platform = profile.platform_type.trim().to_ascii_lowercase();
        if platform.is_empty() {
            platform = default_platform_type();
        }
        profile.platform_type = platform.clone();
        if platform == "autodl" {
            migrate_legacy_endpoints(profile);
        }
        if profile.is_audio() {
            profile.model_families.clear();
        } else if profile.model_families.is_empty() {
            profile.model_families = infer_model_families(&platform, &profile.model);
        }

        let token = legacy_tokens
            .get(&profile.id)
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                if !profile.provider_id.is_empty() {
                    next_tokens
                        .get(&profile.provider_id)
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty())
                } else {
                    None
                }
            })
            .unwrap_or_default();

        let (base_url, billing_mode) = infer_provider_endpoint(&platform, &profile.submit_url);
        let group_key = (platform.clone(), base_url.clone(), token.clone());
        let provider_id = if let Some(existing_id) = group_to_provider.get(&group_key) {
            existing_id.clone()
        } else {
            let count = kind_counts
                .entry((platform.clone(), billing_mode.clone()))
                .and_modify(|c| *c += 1)
                .or_insert(1);
            let id = deterministic_provider_uuid(&format!(
                "drama-craft-provider-v2:{platform}:{base_url}:{count}:{token}"
            ));
            let has_authorization = !token.is_empty();
            if has_authorization {
                next_tokens.insert(id.clone(), token.clone());
            }
            providers.push(PlatformAccount {
                id: id.clone(),
                name: default_provider_name(&platform, &billing_mode, *count),
                platform: platform.clone(),
                billing_mode,
                base_url,
                has_authorization,
                key_expires_at: String::new(),
            });
            group_to_provider.insert(group_key, id.clone());
            id
        };
        profile.provider_id = provider_id;
        profile.has_authorization = !token.is_empty();
    }

    let mut migrated_active: HashMap<String, String> = HashMap::new();
    for (raw_key, id) in &next.active_profile_ids {
        let mapped_family = match raw_key.trim().to_ascii_lowercase().as_str() {
            "autodl" | "h3" => "h3",
            "qianwen" | "wan" => "wan",
            "seedance" => "seedance",
            _ => continue,
        };
        if next
            .profiles
            .iter()
            .any(|p| p.id == *id && p.supports_model(mapped_family))
        {
            migrated_active
                .entry(mapped_family.into())
                .or_insert_with(|| id.clone());
        }
    }
    if let Some(active) = next
        .profiles
        .iter()
        .find(|p| p.id == next.active_profile_id)
    {
        for family in &active.model_families {
            migrated_active
                .entry(family.clone())
                .or_insert_with(|| active.id.clone());
        }
    }
    for family in VALID_MODEL_FAMILIES {
        if !migrated_active.contains_key(family) {
            if let Some(first) = next.profiles.iter().find(|p| p.supports_model(family)) {
                migrated_active.insert(family.into(), first.id.clone());
            }
        }
    }

    next.schema_version = 2;
    next.providers = providers;
    next.active_profile_ids = migrated_active;
    if next.active_profile_id.is_empty()
        || !next.profiles.iter().any(|p| p.id == next.active_profile_id)
    {
        next.active_profile_id = next
            .active_profile_ids
            .get("h3")
            .or_else(|| next.active_profile_ids.get("wan"))
            .or_else(|| next.active_profile_ids.get("seedance"))
            .cloned()
            .unwrap_or_else(|| {
                next.profiles
                    .first()
                    .map(|p| p.id.clone())
                    .unwrap_or_default()
            });
    }
    next_tokens.retain(|_, v| !v.trim().is_empty());
    (next, next_tokens)
}

impl Configuration {
    pub fn active_profile_id_for_model(&self, model_family: &str) -> Option<&str> {
        let key = model_family.trim().to_ascii_lowercase();
        let target = if key.is_empty() { "h3" } else { key.as_str() };
        if let Some(id) = self.active_profile_ids.get(target) {
            if self
                .profiles
                .iter()
                .any(|p| p.id == *id && p.supports_model(target))
            {
                return Some(id.as_str());
            }
        }
        if self
            .profiles
            .iter()
            .any(|p| p.id == self.active_profile_id && p.supports_model(target))
        {
            return Some(self.active_profile_id.as_str());
        }
        self.profiles
            .iter()
            .find(|p| p.supports_model(target))
            .map(|p| p.id.as_str())
    }

    pub fn active_profile_id_for(&self, platform: &str) -> Option<&str> {
        let key = platform.trim().to_ascii_lowercase();
        if VALID_MODEL_FAMILIES.contains(&key.as_str()) {
            return self.active_profile_id_for_model(&key);
        }
        if let Some(id) = self.active_profile_ids.get(&key) {
            if self
                .profiles
                .iter()
                .any(|p| p.id == *id && p.platform_type.eq_ignore_ascii_case(&key))
            {
                return Some(id.as_str());
            }
        }
        if self
            .profiles
            .iter()
            .any(|p| p.id == self.active_profile_id && p.platform_type.eq_ignore_ascii_case(&key))
        {
            return Some(self.active_profile_id.as_str());
        }
        self.profiles
            .iter()
            .find(|p| p.platform_type.eq_ignore_ascii_case(&key))
            .map(|p| p.id.as_str())
    }

    pub fn normalize(mut self) -> Result<Self> {
        self.schema_version = 2;

        // Validate platform accounts (can exist even before routes are added).
        let mut provider_ids = HashSet::new();
        let mut providers_by_id: HashMap<String, (String, String)> = HashMap::new();
        for provider in &mut self.providers {
            if uuid::Uuid::parse_str(&provider.id).is_err() {
                return Err(AppError::new("config", "平台账号标识无效"));
            }
            if !provider_ids.insert(provider.id.clone()) {
                return Err(AppError::new("config", "平台账号标识重复"));
            }
            provider.name = provider.name.trim().to_owned();
            if provider.name.is_empty() {
                return Err(AppError::new("config", "请填写平台账号名称"));
            }
            provider.platform = provider.platform.trim().to_ascii_lowercase();
            if !VALID_PLATFORMS.contains(&provider.platform.as_str()) {
                return Err(AppError::new(
                    "config",
                    "不支持的平台类型，可选 AutoDL、千问 AI 平台或小云雀",
                ));
            }
            provider.billing_mode = provider.billing_mode.trim().to_ascii_lowercase();
            provider.base_url = provider.base_url.trim().trim_end_matches('/').to_owned();
            if provider.base_url.is_empty() {
                provider.base_url = infer_provider_endpoint(&provider.platform, "").0;
            } else {
                validate_http_url(&provider.base_url, "平台基础地址")?;
            }
            provider.key_expires_at = provider.key_expires_at.trim().to_owned();
            if !provider.key_expires_at.is_empty()
                && chrono::NaiveDate::parse_from_str(&provider.key_expires_at, "%Y-%m-%d").is_err()
            {
                return Err(AppError::new(
                    "config",
                    "密钥到期日期格式无效，须为 YYYY-MM-DD",
                ));
            }
            providers_by_id.insert(
                provider.id.clone(),
                (provider.platform.clone(), provider.base_url.clone()),
            );
        }

        if self.profiles.is_empty() {
            self.active_profile_id.clear();
            self.active_profile_ids.clear();
            if self.default_resolution.is_empty() {
                self.default_resolution = default_resolution();
            }
            let empty = HashSet::new();
            self.policy.normalize(&empty, "", &empty, "");
            return Ok(self);
        }

        let mut ids = HashSet::new();
        let mut video_ids = HashSet::new();
        let mut audio_ids = HashSet::new();
        let mut families_by_id: HashMap<String, Vec<String>> = HashMap::new();
        for profile in &mut self.profiles {
            if profile.id != "legacy" && uuid::Uuid::parse_str(&profile.id).is_err() {
                return Err(AppError::new("config", "API 配置标识无效"));
            }
            if !ids.insert(profile.id.clone()) {
                return Err(AppError::new("config", "API 配置标识重复"));
            }
            profile.name = profile.name.trim().to_owned();
            if profile.name.is_empty() {
                return Err(AppError::new("config", "请填写配置名称"));
            }
            profile.provider_id = profile.provider_id.trim().to_owned();
            let Some((provider_platform, provider_base_url)) =
                providers_by_id.get(&profile.provider_id).cloned()
            else {
                return Err(AppError::new("config", "请为模型配置选择有效的平台账号"));
            };
            profile.platform_type = provider_platform;
            let raw_modality = profile.modality.trim().to_ascii_lowercase();
            profile.modality = if raw_modality.is_empty() || raw_modality == "video" {
                "video".into()
            } else if raw_modality == "audio" {
                "audio".into()
            } else {
                return Err(AppError::new(
                    "config",
                    "不支持的模型类型，可选 video 或 audio",
                ));
            };

            profile.notes = profile.notes.trim().to_owned();
            profile.tags = profile
                .tags
                .iter()
                .map(|tag| tag.trim().to_owned())
                .filter(|tag| !tag.is_empty())
                .collect();

            if profile.is_audio() {
                profile.model_families.clear();
                profile.resolutions.clear();
                profile.default_seed.clear();
                profile.upload_url.clear();
                profile.prompt_extend = false;
                profile.watermark = false;
                profile.submit_url = profile.submit_url.trim().trim_end_matches('/').to_owned();
                profile.query_url = profile.query_url.trim().to_owned();
                profile.model = profile.model.trim().to_owned();
                if profile.platform_type == "autodl" {
                    if profile.query_url.is_empty() && !profile.submit_url.is_empty() {
                        if let Ok(url) = reqwest::Url::parse(&profile.submit_url) {
                            profile.query_url = format!(
                                "{}/api/v1/comfyui/comfyui_workflow/result/{{task_id}}",
                                url.origin().ascii_serialization()
                            );
                        }
                    }
                    validate_http_url(&profile.submit_url, "提交任务地址")?;
                    validate_http_url(
                        &profile.query_url.replace("{task_id}", "task-id"),
                        "查询任务地址",
                    )?;
                } else if profile.platform_type == "qianwen" {
                    if profile.model.is_empty() {
                        return Err(AppError::new(
                            "config",
                            "请填写千问音频模型名称（如 qwen-audio-3.1-tts-flash）",
                        ));
                    }
                    if profile.model.chars().any(char::is_whitespace) {
                        return Err(AppError::new("config", "模型名称不能包含空白字符"));
                    }
                    if profile.submit_url.is_empty() {
                        profile.submit_url = format!(
                            "{provider_base_url}/services/aigc/multimodal-generation/generation"
                        );
                    }
                    validate_http_url(&profile.submit_url, "提交任务地址")?;
                    if !profile.query_url.is_empty() {
                        validate_http_url(
                            &profile.query_url.replace("{task_id}", "task-id"),
                            "查询任务地址",
                        )?;
                    }
                } else {
                    if profile.model.is_empty() {
                        return Err(AppError::new("config", "请填写音频模型名称"));
                    }
                    if profile.model.chars().any(char::is_whitespace) {
                        return Err(AppError::new("config", "模型名称不能包含空白字符"));
                    }
                    if !profile.submit_url.is_empty() {
                        validate_http_url(&profile.submit_url, "提交任务地址")?;
                    }
                    if !profile.query_url.is_empty() {
                        validate_http_url(
                            &profile.query_url.replace("{task_id}", "task-id"),
                            "查询任务地址",
                        )?;
                    }
                }
                audio_ids.insert(profile.id.clone());
                continue;
            }

            // Normalize optional model_families tags for video routes (no longer locks projects).
            let mut normalized_families = Vec::new();
            let mut seen_families = HashSet::new();
            for raw_family in &profile.model_families {
                let key = raw_family.trim().to_ascii_lowercase();
                if key.is_empty() {
                    continue;
                }
                if !VALID_MODEL_FAMILIES.contains(&key.as_str()) {
                    return Err(AppError::new("config", "适用提示词参考族无效"));
                }
                if seen_families.insert(key.clone()) {
                    normalized_families.push(key);
                }
            }
            profile.model_families = normalized_families;

            if profile.platform_type == "autodl" {
                migrate_legacy_endpoints(profile);
                profile.model.clear();
                profile.upload_url.clear();
                profile.prompt_extend = false;
            } else if profile.platform_type == "qianwen" {
                profile.model = profile.model.trim().to_owned();
                if profile.model.is_empty() {
                    return Err(AppError::new(
                        "config",
                        "请填写千问模型名称（如 happywan、happywan-prime 或 wan3.0-video）",
                    ));
                }
                if profile.model.chars().any(char::is_whitespace) {
                    return Err(AppError::new("config", "模型名称不能包含空白字符"));
                }
                if profile.submit_url.trim().is_empty() {
                    profile.submit_url = format!(
                        "{provider_base_url}/services/aigc/video-generation/video-synthesis"
                    );
                }
                if profile.query_url.trim().is_empty() {
                    profile.query_url = format!("{provider_base_url}/tasks/{{task_id}}");
                }
                profile.default_seed.clear();
                profile.upload_url.clear();
            } else if profile.platform_type == "xiaoyunque" {
                profile.model = profile.model.trim().to_owned();
                if profile.model.is_empty() {
                    return Err(AppError::new(
                        "config",
                        "请填写小云雀模型名称（如 MiniMax-H3、wan3.0 或 Seedance_2.5）",
                    ));
                }
                if profile.model.chars().any(char::is_whitespace) {
                    return Err(AppError::new("config", "模型名称不能包含空白字符"));
                }
                if profile.submit_url.trim().is_empty() {
                    profile.submit_url = format!("{provider_base_url}/api/biz/v1/skill/submit_run");
                }
                if profile.query_url.trim().is_empty() {
                    profile.query_url =
                        format!("{provider_base_url}/api/biz/v1/agent/query_generate_video_result");
                }
                if profile.upload_url.trim().is_empty() {
                    profile.upload_url =
                        format!("{provider_base_url}/api/biz/v1/skill/upload_file");
                }
                profile.default_seed.clear();
                profile.prompt_extend = false;
            }

            profile.submit_url = profile.submit_url.trim().trim_end_matches('/').to_owned();
            profile.query_url = profile.query_url.trim().to_owned();
            profile.upload_url = profile.upload_url.trim().trim_end_matches('/').to_owned();
            profile.default_seed = profile.default_seed.trim().to_owned();
            validate_http_url(&profile.submit_url, "提交任务地址")?;
            let query = validate_http_url(
                &profile.query_url.replace("{task_id}", "task-id"),
                "查询任务地址",
            )?;
            if profile.platform_type != "xiaoyunque"
                && !profile.query_url.contains("{task_id}")
                && query.path().trim_matches('/').is_empty()
            {
                return Err(AppError::new(
                    "config",
                    "查询任务地址须包含 {task_id}，或指向可追加 task_id 的路径",
                ));
            }
            if profile.platform_type == "xiaoyunque" {
                validate_http_url(&profile.upload_url, "素材上传地址")?;
            }

            let resolutions = parse_resolutions_json(&profile.resolutions)?;
            if profile.platform_type == "qianwen" {
                for item in &resolutions {
                    parse_happywan_resolution(item)?;
                }
            } else if profile.platform_type == "xiaoyunque" {
                for item in &resolutions {
                    parse_xiaoyunque_resolution(item)?;
                }
            }
            profile.resolutions = serde_json::to_string(&resolutions).unwrap_or_default();
            if profile.platform_type == "autodl"
                && !profile.default_seed.is_empty()
                && profile.default_seed.parse::<i64>().is_err()
            {
                return Err(AppError::new("config", "默认 seed 须为整数，或留空"));
            }
            video_ids.insert(profile.id.clone());
            families_by_id.insert(profile.id.clone(), profile.model_families.clone());
        }

        let mut normalized_active_ids: HashMap<String, String> = HashMap::new();
        for (family, id) in &self.active_profile_ids {
            let key = family.trim().to_ascii_lowercase();
            if !VALID_MODEL_FAMILIES.contains(&key.as_str()) {
                continue;
            }
            let id = id.trim();
            if id.is_empty() {
                continue;
            }
            if let Some(route_families) = families_by_id.get(id) {
                if route_families.iter().any(|item| item == &key) {
                    normalized_active_ids.insert(key, id.to_owned());
                }
            }
        }
        if !self.active_profile_id.is_empty() {
            if !ids.contains(&self.active_profile_id) {
                return Err(AppError::new("config", "请选择当前使用的 API 配置"));
            }
            if !video_ids.contains(&self.active_profile_id) {
                self.active_profile_id.clear();
            }
        }
        if !self.active_profile_id.is_empty() {
            if let Some(route_families) = families_by_id.get(&self.active_profile_id) {
                for family in route_families {
                    normalized_active_ids
                        .entry(family.clone())
                        .or_insert_with(|| self.active_profile_id.clone());
                }
            }
        } else if let Some(first_active) = normalized_active_ids
            .get("h3")
            .or_else(|| normalized_active_ids.get("wan"))
            .or_else(|| normalized_active_ids.get("seedance"))
            .filter(|id| video_ids.contains(id.as_str()))
            .cloned()
        {
            self.active_profile_id = first_active;
        } else {
            self.active_profile_id = self
                .profiles
                .iter()
                .find(|p| p.is_video())
                .map(|p| p.id.clone())
                .unwrap_or_default();
        }
        for family in VALID_MODEL_FAMILIES {
            if !normalized_active_ids.contains_key(family) {
                if let Some(first) = self
                    .profiles
                    .iter()
                    .find(|profile| profile.supports_model(family))
                {
                    normalized_active_ids.insert(family.into(), first.id.clone());
                }
            }
        }
        self.active_profile_ids = normalized_active_ids;
        if let Some(active) = self
            .profiles
            .iter()
            .find(|profile| profile.id == self.active_profile_id)
        {
            if let Ok(items) = parse_resolutions_json(&active.resolutions) {
                if self.default_resolution.is_empty()
                    || !items.iter().any(|item| item == &self.default_resolution)
                {
                    self.default_resolution = items[0].clone();
                }
            }
        } else if self.default_resolution.is_empty() {
            self.default_resolution = default_resolution();
        }
        let fallback_audio = self
            .profiles
            .iter()
            .find(|p| p.is_audio())
            .map(|p| p.id.as_str())
            .unwrap_or("");
        self.policy.normalize(
            &video_ids,
            &self.active_profile_id,
            &audio_ids,
            fallback_audio,
        );
        Ok(self)
    }
}

pub fn parse_resolutions_list(raw: &str) -> Vec<String> {
    parse_resolutions_json(raw).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn autodl_provider() -> PlatformAccount {
        PlatformAccount {
            id: uuid::Uuid::new_v4().to_string(),
            name: "AutoDL 测试".into(),
            platform: "autodl".into(),
            billing_mode: String::new(),
            base_url: "https://example.test".into(),
            has_authorization: true,
            key_expires_at: String::new(),
        }
    }

    fn config() -> Configuration {
        let provider = autodl_provider();
        Configuration {
            schema_version: 2,
            providers: vec![provider.clone()],
            profiles: vec![ApiProfile {
                id: "legacy".into(),
                name: " Default ".into(),
                platform_type: "autodl".into(),
                provider_id: provider.id,
                model_families: vec!["h3".into()],
                submit_url: " https://example.test/api/submit ".into(),
                query_url: "https://example.test/api/result/{task_id}".into(),
                resolutions: r#"["480p横(864*480)","768p横(1376*768)"]"#.into(),
                default_seed: "123".into(),
                has_authorization: true,
                ..Default::default()
            }],
            active_profile_id: "legacy".into(),
            active_profile_ids: HashMap::new(),
            default_resolution: default_resolution(),
            policy: GenerationPolicy::default(),
        }
    }

    #[test]
    fn normalizes_profiles_and_validates_selection() {
        let normalized = config().normalize().unwrap();
        assert_eq!(
            normalized.profiles[0].submit_url,
            "https://example.test/api/submit"
        );
        assert_eq!(normalized.profiles[0].name, "Default");
        assert_eq!(normalized.active_profile_id_for_model("h3"), Some("legacy"));
        let mut invalid = config();
        invalid.active_profile_id = "missing".into();
        assert!(invalid.normalize().is_err());
        let mut duplicate = config();
        duplicate.profiles.push(duplicate.profiles[0].clone());
        assert!(duplicate.normalize().is_err());

        let mut orphan = config();
        orphan.profiles[0].provider_id = uuid::Uuid::new_v4().to_string();
        assert!(orphan.normalize().is_err());

        let mut no_family = config();
        no_family.profiles[0].model_families.clear();
        assert!(no_family.normalize().is_ok());

        let empty = Configuration {
            schema_version: 2,
            providers: Vec::new(),
            profiles: Vec::new(),
            active_profile_id: "deleted-profile".into(),
            active_profile_ids: HashMap::new(),
            default_resolution: default_resolution(),
            policy: GenerationPolicy::default(),
        }
        .normalize()
        .unwrap();
        assert_eq!(empty.active_profile_id, "");
    }

    #[test]
    fn migrates_v1_profiles_and_deduplicates_shared_platform_tokens() {
        let p1 = uuid::Uuid::new_v4().to_string();
        let p2 = uuid::Uuid::new_v4().to_string();
        let p3 = uuid::Uuid::new_v4().to_string();
        let p4 = uuid::Uuid::new_v4().to_string();
        let legacy = Configuration {
            schema_version: 0,
            providers: Vec::new(),
            profiles: vec![
                ApiProfile {
                    id: "legacy".into(),
                    name: "AutoDL U30".into(),
                    platform_type: String::new(),
                    submit_url:
                        "https://autodl.art/api/v1/comfyui/comfyui_workflow/minimax_h3_zm_u30"
                            .into(),
                    ..Default::default()
                },
                ApiProfile {
                    id: p1.clone(),
                    name: "AutoDL 803".into(),
                    platform_type: "autodl".into(),
                    submit_url:
                        "https://autodl.art/api/v1/comfyui/comfyui_workflow/minimax_h3_803".into(),
                    ..Default::default()
                },
                ApiProfile {
                    id: p2.clone(),
                    name: "AutoDL 另一账号".into(),
                    platform_type: "autodl".into(),
                    submit_url:
                        "https://autodl.art/api/v1/comfyui/comfyui_workflow/minimax_h3_zm_u24"
                            .into(),
                    ..Default::default()
                },
                ApiProfile {
                    id: p3.clone(),
                    name: "千问 HappyWan".into(),
                    platform_type: "qianwen".into(),
                    submit_url:
                        "https://maas.qianwenaiapi.com/api/v1/services/aigc/video-generation/video-synthesis"
                            .into(),
                    query_url: "https://maas.qianwenaiapi.com/api/v1/tasks/{task_id}".into(),
                    resolutions: r#"["720P横(16:9)"]"#.into(),
                    model: "happywan".into(),
                    ..Default::default()
                },
                ApiProfile {
                    id: p4.clone(),
                    name: "千问 Prime".into(),
                    platform_type: "qianwen".into(),
                    submit_url:
                        "https://maas.qianwenaiapi.com/api/v1/services/aigc/video-generation/video-synthesis"
                            .into(),
                    query_url: "https://maas.qianwenaiapi.com/api/v1/tasks/{task_id}".into(),
                    resolutions: r#"["720P横(16:9)"]"#.into(),
                    model: "happywan-prime".into(),
                    ..Default::default()
                },
            ],
            active_profile_id: "legacy".into(),
            active_profile_ids: HashMap::from([
                ("autodl".into(), p1.clone()),
                ("qianwen".into(), p4.clone()),
            ]),
            default_resolution: String::new(),
            policy: GenerationPolicy::default(),
        };
        let legacy_tokens = HashMap::from([
            ("legacy".into(), "Token same".into()),
            (p1.clone(), " Token same ".into()),
            (p2.clone(), "Token other".into()),
            (p3.clone(), "sk-ws-shared".into()),
            (p4.clone(), "sk-ws-shared".into()),
        ]);

        let (migrated, provider_tokens) = migrate_v1(&legacy, &legacy_tokens, &HashMap::new());
        assert_eq!(migrated.schema_version, 2);
        // Should collapse to 3 providers: AutoDL #1 (same token), AutoDL #2 (other), Qianwen PAYG
        assert_eq!(migrated.providers.len(), 3);
        assert_eq!(
            migrated.profiles[0].provider_id,
            migrated.profiles[1].provider_id
        );
        assert_ne!(
            migrated.profiles[0].provider_id,
            migrated.profiles[2].provider_id
        );
        assert_eq!(
            migrated.profiles[3].provider_id,
            migrated.profiles[4].provider_id
        );
        assert_eq!(
            provider_tokens
                .get(&migrated.profiles[3].provider_id)
                .map(String::as_str),
            Some("sk-ws-shared")
        );
        assert_eq!(
            migrated.active_profile_id_for_model("h3"),
            Some(p1.as_str())
        );
        assert_eq!(
            migrated.active_profile_id_for_model("wan"),
            Some(p4.as_str())
        );
        assert!(migrated.profiles[0].query_url.contains("{task_id}"));
        assert!(migrated.profiles[0].resolutions.contains("960p横"));
        assert_eq!(migrated.profiles[0].default_seed, "548628410878779");
        assert!(migrated.clone().normalize().is_ok());
    }

    #[test]
    fn supports_cross_platform_routes_and_xiaoyunque_validation() {
        let mut cfg = config();
        let qianwen_provider = PlatformAccount {
            id: uuid::Uuid::new_v4().to_string(),
            name: "千问按量".into(),
            platform: "qianwen".into(),
            billing_mode: "payg".into(),
            base_url: "https://maas.qianwenaiapi.com/api/v1".into(),
            has_authorization: true,
            key_expires_at: String::new(),
        };
        let xyq_provider = PlatformAccount {
            id: uuid::Uuid::new_v4().to_string(),
            name: "小云雀主账号".into(),
            platform: "xiaoyunque".into(),
            billing_mode: String::new(),
            base_url: "https://xyq.jianying.com".into(),
            has_authorization: true,
            key_expires_at: "2027-01-20".into(),
        };
        cfg.providers.push(qianwen_provider.clone());
        cfg.providers.push(xyq_provider.clone());

        let wan_id = uuid::Uuid::new_v4().to_string();
        let xyq_h3_id = uuid::Uuid::new_v4().to_string();
        let xyq_seedance_id = uuid::Uuid::new_v4().to_string();

        cfg.profiles.push(ApiProfile {
            id: wan_id.clone(),
            name: " HappyWan ".into(),
            platform_type: "qianwen".into(),
            provider_id: qianwen_provider.id.clone(),
            model_families: vec!["wan".into()],
            submit_url: "https://maas.qianwenaiapi.com/api/v1/services/aigc/video-generation/video-synthesis/".into(),
            query_url: "https://maas.qianwenaiapi.com/api/v1/tasks/{task_id}".into(),
            resolutions: r#"["720P横(16:9)","1080P竖(9:16)","720P自适应(adaptive)"]"#.into(),
            default_seed: "12345".into(),
            model: " happywan-prime ".into(),
            audio: true,
            watermark: false,
            ..Default::default()
        });
        cfg.profiles.push(ApiProfile {
            id: xyq_h3_id.clone(),
            name: "小云雀 MiniMax-H3".into(),
            platform_type: "xiaoyunque".into(),
            provider_id: xyq_provider.id.clone(),
            model_families: vec!["h3".into()],
            resolutions: r#"["720p横(16:9)","720p竖(9:16)"]"#.into(),
            model: "MiniMax-H3".into(),
            ..Default::default()
        });
        cfg.profiles.push(ApiProfile {
            id: xyq_seedance_id.clone(),
            name: "小云雀 Seedance 2.5".into(),
            platform_type: "xiaoyunque".into(),
            provider_id: xyq_provider.id.clone(),
            model_families: vec!["seedance".into()],
            resolutions: r#"["720p横(16:9)","480p竖(9:16)"]"#.into(),
            model: "Seedance_2.5".into(),
            ..Default::default()
        });
        cfg.active_profile_ids
            .insert("h3".into(), xyq_h3_id.clone());
        cfg.active_profile_ids.insert("wan".into(), wan_id.clone());
        cfg.active_profile_ids
            .insert("seedance".into(), xyq_seedance_id.clone());

        let normalized = cfg.normalize().unwrap();
        assert_eq!(
            normalized.active_profile_id_for_model("h3"),
            Some(xyq_h3_id.as_str())
        );
        assert_eq!(
            normalized.active_profile_id_for_model("wan"),
            Some(wan_id.as_str())
        );
        assert_eq!(
            normalized.active_profile_id_for_model("seedance"),
            Some(xyq_seedance_id.as_str())
        );

        let xyq = normalized
            .profiles
            .iter()
            .find(|p| p.id == xyq_h3_id)
            .unwrap();
        assert_eq!(
            xyq.submit_url,
            "https://xyq.jianying.com/api/biz/v1/skill/submit_run"
        );
        assert_eq!(
            xyq.query_url,
            "https://xyq.jianying.com/api/biz/v1/agent/query_generate_video_result"
        );
        assert_eq!(
            xyq.upload_url,
            "https://xyq.jianying.com/api/biz/v1/skill/upload_file"
        );

        let wan = normalized.profiles.iter().find(|p| p.id == wan_id).unwrap();
        assert_eq!(wan.model, "happywan-prime");
        assert_eq!(wan.default_seed, "");
        assert!(!wan.submit_url.ends_with('/'));

        // Reject missing model or invalid resolution for qianwen/xiaoyunque
        let mut no_model = normalized.clone();
        no_model.profiles[1].model.clear();
        assert!(no_model.normalize().is_err());

        let mut bad_res = normalized.clone();
        bad_res.profiles[1].resolutions = r#"["768p横"]"#.into();
        assert!(bad_res.normalize().is_err());

        let mut bad_xyq_res = normalized.clone();
        bad_xyq_res.profiles[2].resolutions = r#"["720p自适应(adaptive)"]"#.into();
        assert!(bad_xyq_res.normalize().is_err());
    }

    #[test]
    fn parses_resolutions_and_normalizes_model_families() {
        assert_eq!(
            parse_happywan_resolution("720P横(16:9)").unwrap(),
            ("720P", "16:9")
        );
        assert_eq!(
            parse_happywan_resolution("1080p竖(9:16)").unwrap(),
            ("1080P", "9:16")
        );
        assert_eq!(
            parse_happywan_resolution("480P自适应(adaptive)").unwrap(),
            ("480P", "adaptive")
        );
        assert_eq!(
            parse_happywan_resolution("720P(4:3)").unwrap(),
            ("720P", "4:3")
        );
        assert_eq!(
            parse_happywan_resolution("720p横").unwrap(),
            ("720P", "16:9")
        );
        assert_eq!(
            parse_happywan_resolution("1080P").unwrap(),
            ("1080P", "adaptive")
        );
        assert!(parse_happywan_resolution("768p横").is_err());
        assert!(parse_happywan_resolution("720P(5:4)").is_err());

        assert_eq!(
            parse_xiaoyunque_resolution("720p横(16:9)").unwrap(),
            ("720p", "16:9")
        );
        assert_eq!(
            parse_xiaoyunque_resolution("1080P竖(9:16)").unwrap(),
            ("1080p", "9:16")
        );
        assert!(parse_xiaoyunque_resolution("720p(adaptive)").is_err());

        assert_eq!(normalize_model_family("h3").unwrap(), "h3");
        assert_eq!(normalize_model_family("wan").unwrap(), "wan");
        assert_eq!(normalize_model_family("seedance").unwrap(), "seedance");
        assert!(normalize_model_family("unknown").is_err());
    }

    #[test]
    fn migrates_standard_h3_workflows_with_their_own_seeds() {
        for (workflow, seed) in [
            ("minimax_h3_zm_u30", "548628410878779"),
            ("minimax_h3_zm_u24", "683072603085674"),
            ("minimax_h3_image_audio_to_video_v2_15s", "731242627237534"),
        ] {
            let mut legacy = config();
            let profile = &mut legacy.profiles[0];
            profile.submit_url =
                format!("https://autodl.art/api/v1/comfyui/comfyui_workflow/{workflow}");
            profile.resolutions.clear();
            profile.default_seed.clear();
            let normalized = legacy.normalize().unwrap();
            let profile = &normalized.profiles[0];
            assert_eq!(
                parse_resolutions_json(&profile.resolutions).unwrap(),
                vec!["480p横", "480p竖", "768p横", "768p竖", "960p横", "960p竖"]
            );
            assert_eq!(profile.default_seed, seed, "{workflow}");
        }
    }

    #[test]
    fn migrates_h3_803_without_overwriting_custom_values() {
        let mut legacy = config();
        let profile = &mut legacy.profiles[0];
        profile.submit_url =
            "https://autodl.art/api/v1/comfyui/comfyui_workflow/minimax_h3_803".into();
        profile.query_url.clear();
        profile.resolutions.clear();
        profile.default_seed.clear();
        let mut normalized = legacy.normalize().unwrap();
        let profile = &normalized.profiles[0];
        assert_eq!(profile.default_seed, "803");
        assert_eq!(
            parse_resolutions_json(&profile.resolutions).unwrap(),
            vec![
                "480p竖(480*864)",
                "768p竖(768*1376)",
                "1088p竖(1088*1920)",
                "1440p竖(1440*2560)",
                "480p横(864*480)",
                "768p横(1376*768)",
                "1088p横(1920*1088)",
                "1440p横(2560*1440)",
            ]
        );
        assert_eq!(
            profile.query_url,
            "https://autodl.art/api/v1/comfyui/comfyui_workflow/result/{task_id}"
        );
        normalized.profiles[0].default_seed = "42".into();
        normalized.profiles[0].resolutions = r#"["768p横(1376*768)"]"#.into();
        let custom = normalized.normalize().unwrap();
        assert_eq!(custom.profiles[0].default_seed, "42");
        assert_eq!(custom.profiles[0].resolutions, r#"["768p横(1376*768)"]"#);
    }

    #[test]
    fn rejects_credentials_in_portable_endpoint_metadata() {
        for url in [
            "file:///tmp/api",
            "https://user:secret@example.test",
            "https://example.test?key=secret",
        ] {
            let mut invalid = config();
            invalid.profiles[0].submit_url = url.into();
            assert!(invalid.normalize().is_err());
        }
    }

    #[test]
    fn allows_deleting_last_video_route_while_audio_route_remains() {
        let provider = autodl_provider();
        let audio_id = uuid::Uuid::new_v4().to_string();
        let audio_only = Configuration {
            schema_version: 2,
            providers: vec![provider.clone()],
            profiles: vec![ApiProfile {
                id: audio_id.clone(),
                name: "默认音频 API".into(),
                platform_type: "autodl".into(),
                modality: "audio".into(),
                provider_id: provider.id.clone(),
                submit_url: "https://autodl.art/api/v1/comfyui/comfyui_workflow/indextts2-v1"
                    .into(),
                query_url: "https://autodl.art/api/v1/comfyui/comfyui_workflow/result/{task_id}"
                    .into(),
                has_authorization: true,
                ..Default::default()
            }],
            active_profile_id: String::new(),
            active_profile_ids: HashMap::from([("h3".into(), audio_id.clone())]),
            default_resolution: default_resolution(),
            policy: GenerationPolicy::default(),
        };

        let normalized = audio_only.normalize().unwrap();
        assert_eq!(normalized.active_profile_id, "");
        assert!(normalized.active_profile_ids.is_empty());
        assert_eq!(normalized.policy.default_audio_route_id, audio_id);
        assert!(!normalized.profiles[0].supports_model("h3"));

        let (reloaded, _) = migrate_v1(&normalized, &HashMap::new(), &HashMap::new());
        assert!(reloaded.profiles[0].model_families.is_empty());
        assert!(!reloaded.profiles[0].supports_model("h3"));

        let mut bad_expiry = config();
        bad_expiry.providers[0].key_expires_at = "2027/01/20".into();
        assert!(bad_expiry.normalize().is_err());

        let mut good_expiry = config();
        good_expiry.providers[0].key_expires_at = " 2027-01-20 ".into();
        let ok = good_expiry.normalize().unwrap();
        assert_eq!(ok.providers[0].key_expires_at, "2027-01-20");
    }
}

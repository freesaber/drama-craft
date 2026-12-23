use crate::storage::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const SETTINGS_SCHEMA_VERSION: u32 = 3;
pub const VALID_PLATFORMS: [&str; 4] = ["autodl", "qianwen", "xiaoyunque", "custom"];
pub const VALID_MODALITIES: [&str; 2] = ["tts", "render"];
pub const VALID_ENGINES: [&str; 3] = ["workbench", "eevee", "cycles"];

fn default_platform_type() -> String {
    "custom".into()
}

fn default_modality() -> String {
    "tts".into()
}

fn default_schema_version() -> u32 {
    SETTINGS_SCHEMA_VERSION
}

fn default_engine() -> String {
    "workbench".into()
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

fn default_preview_samples() -> u32 {
    16
}

fn default_final_samples() -> u32 {
    64
}

fn default_fps() -> u32 {
    24
}

fn default_final_output_mode() -> String {
    "png_sequence".into()
}

pub fn platform_label(platform: &str) -> &'static str {
    match platform.trim().to_ascii_lowercase().as_str() {
        "qianwen" => "千问 AI 平台",
        "xiaoyunque" => "小云雀",
        "autodl" => "AutoDL",
        _ => "通用 HTTP / 自定义",
    }
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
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

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiProfile {
    pub id: String,
    pub name: String,
    #[serde(rename = "type", default = "default_platform_type")]
    pub platform_type: String,
    /// `"tts"` or `"render"`
    #[serde(default = "default_modality")]
    pub modality: String,
    #[serde(default)]
    pub provider_id: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub submit_url: String,
    #[serde(default)]
    pub query_url: String,
    #[serde(default)]
    pub has_authorization: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

impl Default for ApiProfile {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            platform_type: default_platform_type(),
            modality: default_modality(),
            provider_id: String::new(),
            model: String::new(),
            submit_url: String::new(),
            query_url: String::new(),
            has_authorization: false,
            notes: String::new(),
            tags: Vec::new(),
        }
    }
}

impl ApiProfile {
    pub fn is_tts(&self) -> bool {
        self.modality.trim().eq_ignore_ascii_case("tts")
    }

    pub fn is_render(&self) -> bool {
        self.modality.trim().eq_ignore_ascii_case("render")
    }

    /// Honestly report whether DramaCraft currently ships an HTTP wire adapter for this route.
    pub fn adapter_status(&self) -> &'static str {
        let plat = self.platform_type.trim().to_ascii_lowercase();
        if self.is_tts() {
            match plat.as_str() {
                "autodl" | "qianwen" | "custom" => {
                    if self.submit_url.trim().is_empty() {
                        "missing_endpoint"
                    } else {
                        "ready"
                    }
                }
                _ => "pending_adapter",
            }
        } else {
            match plat.as_str() {
                "autodl" | "custom" => {
                    if self.submit_url.trim().is_empty() {
                        "missing_endpoint"
                    } else {
                        "ready"
                    }
                }
                _ => "pending_adapter",
            }
        }
    }

    pub fn is_executable(&self) -> bool {
        self.adapter_status() == "ready"
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlenderConfig {
    #[serde(default)]
    pub executable_path: String,
    #[serde(default)]
    pub detected_version: String,
    /// Local preview default. On older GPUs (e.g. Intel HD 4600) `workbench` is safest.
    #[serde(default = "default_engine")]
    pub default_engine: String,
    #[serde(default = "default_preview_width")]
    pub preview_width: u32,
    #[serde(default = "default_preview_height")]
    pub preview_height: u32,
    #[serde(default = "default_final_width")]
    pub final_width: u32,
    #[serde(default = "default_final_height")]
    pub final_height: u32,
    #[serde(default = "default_preview_samples")]
    pub preview_samples: u32,
    #[serde(default = "default_final_samples")]
    pub final_samples: u32,
    #[serde(default = "default_fps")]
    pub default_fps: u32,
    /// `"png_sequence"` or `"mp4"`
    #[serde(default = "default_final_output_mode")]
    pub final_output_mode: String,
}

impl Default for BlenderConfig {
    fn default() -> Self {
        Self {
            executable_path: String::new(),
            detected_version: String::new(),
            default_engine: default_engine(),
            preview_width: default_preview_width(),
            preview_height: default_preview_height(),
            final_width: default_final_width(),
            final_height: default_final_height(),
            preview_samples: default_preview_samples(),
            final_samples: default_final_samples(),
            default_fps: default_fps(),
            final_output_mode: default_final_output_mode(),
        }
    }
}

impl BlenderConfig {
    pub fn normalize(mut self) -> Self {
        self.executable_path = self.executable_path.trim().to_owned();
        self.detected_version = self.detected_version.trim().to_owned();
        let eng = self.default_engine.trim().to_ascii_lowercase();
        self.default_engine = if VALID_ENGINES.contains(&eng.as_str()) {
            eng
        } else {
            default_engine()
        };
        self.preview_width = self.preview_width.clamp(160, 4096);
        self.preview_height = self.preview_height.clamp(90, 4096);
        self.final_width = self.final_width.clamp(320, 7680);
        self.final_height = self.final_height.clamp(180, 4320);
        self.preview_samples = self.preview_samples.clamp(1, 512);
        self.final_samples = self.final_samples.clamp(1, 4096);
        self.default_fps = self.default_fps.clamp(1, 120);
        self.final_output_mode = if self.final_output_mode.trim().eq_ignore_ascii_case("mp4") {
            "mp4".into()
        } else {
            "png_sequence".into()
        };
        self
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Configuration {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub providers: Vec<PlatformAccount>,
    #[serde(default)]
    pub profiles: Vec<ApiProfile>,
    #[serde(default)]
    pub default_tts_route_id: String,
    #[serde(default)]
    pub default_render_route_id: String,
}

pub fn validate_http_url(raw: &str, label: &str) -> Result<reqwest::Url> {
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

impl Configuration {
    pub fn normalize(mut self) -> Result<Self> {
        self.schema_version = SETTINGS_SCHEMA_VERSION;
        let mut provider_ids = HashSet::new();
        let mut provider_platforms = std::collections::HashMap::new();
        let mut provider_base_urls = std::collections::HashMap::new();
        for prov in &mut self.providers {
            prov.id = prov.id.trim().to_owned();
            if uuid::Uuid::parse_str(&prov.id).is_err() {
                return Err(AppError::new("config", "平台账号 ID 无效"));
            }
            if !provider_ids.insert(prov.id.clone()) {
                return Err(AppError::new("config", "平台账号 ID 重复"));
            }
            prov.name = prov.name.trim().to_owned();
            if prov.name.is_empty() {
                return Err(AppError::new("config", "请填写平台账号名称"));
            }
            prov.platform = prov.platform.trim().to_ascii_lowercase();
            if !VALID_PLATFORMS.contains(&prov.platform.as_str()) {
                return Err(AppError::new(
                    "config",
                    "不支持的平台类型（可选 autodl / qianwen / xiaoyunque / custom）",
                ));
            }
            prov.base_url = prov.base_url.trim().trim_end_matches('/').to_owned();
            if !prov.base_url.is_empty() {
                validate_http_url(&prov.base_url, "平台地址")?;
            }
            prov.billing_mode = prov.billing_mode.trim().to_owned();
            prov.key_expires_at = prov.key_expires_at.trim().to_owned();
            prov.has_authorization = false;
            provider_platforms.insert(prov.id.clone(), prov.platform.clone());
            provider_base_urls.insert(prov.id.clone(), prov.base_url.clone());
        }

        let mut profile_ids = HashSet::new();
        let mut tts_ids = HashSet::new();
        let mut render_ids = HashSet::new();
        for profile in &mut self.profiles {
            profile.id = profile.id.trim().to_owned();
            if uuid::Uuid::parse_str(&profile.id).is_err() {
                return Err(AppError::new("config", "路由配置 ID 无效"));
            }
            if !profile_ids.insert(profile.id.clone()) {
                return Err(AppError::new("config", "路由配置 ID 重复"));
            }
            profile.name = profile.name.trim().to_owned();
            if profile.name.is_empty() {
                return Err(AppError::new("config", "请填写路由名称"));
            }
            profile.provider_id = profile.provider_id.trim().to_owned();
            let Some(plat) = provider_platforms.get(&profile.provider_id) else {
                return Err(AppError::new("config", "请为路由选择有效的平台账号"));
            };
            profile.platform_type = plat.clone();
            profile.modality = profile.modality.trim().to_ascii_lowercase();
            if !VALID_MODALITIES.contains(&profile.modality.as_str()) {
                return Err(AppError::new(
                    "config",
                    "不支持的路由类型（可选 tts 或 render）",
                ));
            }
            profile.model = profile.model.trim().to_owned();
            profile.submit_url = profile.submit_url.trim().trim_end_matches('/').to_owned();
            profile.query_url = profile.query_url.trim().to_owned();
            if profile.is_tts() && profile.platform_type == "qianwen" {
                if profile.model.is_empty() {
                    profile.model = "qwen-audio-3.1-tts-plus".into();
                }
                if profile.submit_url.is_empty() {
                    let base = provider_base_urls
                        .get(&profile.provider_id)
                        .map(|s| s.trim_end_matches('/'))
                        .filter(|s| !s.is_empty())
                        .unwrap_or("https://maas.qianwenaiapi.com/api/v1");
                    profile.submit_url = format!("{base}/services/audio/tts/SpeechSynthesizer");
                }
            }
            profile.notes = profile.notes.trim().to_owned();
            profile.tags = profile
                .tags
                .iter()
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty())
                .collect();
            profile.has_authorization = false;

            if !profile.submit_url.is_empty() {
                validate_http_url(&profile.submit_url, "提交地址")?;
            }
            if !profile.query_url.is_empty() {
                validate_http_url(&profile.query_url.replace("{task_id}", "probe"), "查询地址")?;
            }
            if profile.is_tts() {
                tts_ids.insert(profile.id.clone());
            } else {
                render_ids.insert(profile.id.clone());
            }
        }

        self.default_tts_route_id = self.default_tts_route_id.trim().to_owned();
        if !self.default_tts_route_id.is_empty() && !tts_ids.contains(&self.default_tts_route_id) {
            self.default_tts_route_id.clear();
        }
        if self.default_tts_route_id.is_empty() {
            if let Some(first) = self.profiles.iter().find(|p| p.is_tts()) {
                self.default_tts_route_id = first.id.clone();
            }
        }

        self.default_render_route_id = self.default_render_route_id.trim().to_owned();
        if !self.default_render_route_id.is_empty()
            && !render_ids.contains(&self.default_render_route_id)
        {
            self.default_render_route_id.clear();
        }
        if self.default_render_route_id.is_empty() {
            if let Some(first) = self.profiles.iter().find(|p| p.is_render()) {
                self.default_render_route_id = first.id.clone();
            }
        }

        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_tts_and_custom_render_routes_and_rejects_url_credentials() {
        let prov_id = uuid::Uuid::new_v4().to_string();
        let tts_id = uuid::Uuid::new_v4().to_string();
        let render_id = uuid::Uuid::new_v4().to_string();
        let cfg = Configuration {
            schema_version: 3,
            providers: vec![PlatformAccount {
                id: prov_id.clone(),
                name: "自建 GPU".into(),
                platform: "custom".into(),
                base_url: "https://gpu.example.test".into(),
                ..Default::default()
            }],
            profiles: vec![
                ApiProfile {
                    id: tts_id.clone(),
                    name: "IndexTTS".into(),
                    modality: "tts".into(),
                    provider_id: prov_id.clone(),
                    submit_url: "https://gpu.example.test/tts/submit".into(),
                    query_url: "https://gpu.example.test/tts/result/{task_id}".into(),
                    ..Default::default()
                },
                ApiProfile {
                    id: render_id.clone(),
                    name: "Blender 3.6 Worker".into(),
                    modality: "render".into(),
                    provider_id: prov_id.clone(),
                    submit_url: "https://gpu.example.test/render/submit".into(),
                    query_url: "https://gpu.example.test/render/result/{task_id}".into(),
                    ..Default::default()
                },
            ],
            default_tts_route_id: String::new(),
            default_render_route_id: String::new(),
        }
        .normalize()
        .unwrap();
        assert_eq!(cfg.default_tts_route_id, tts_id);
        assert_eq!(cfg.default_render_route_id, render_id);
        assert!(cfg.profiles[0].is_executable());
        assert!(cfg.profiles[1].is_executable());

        let mut bad = cfg;
        bad.profiles[0].submit_url = "https://user:secret@gpu.example.test/tts".into();
        assert!(bad.normalize().is_err());
    }
}

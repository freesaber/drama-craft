use crate::storage::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

fn default_platform_type() -> String {
    "autodl".into()
}

fn default_true() -> bool {
    true
}

pub fn platform_for_project_model(video_model: &str) -> Result<&'static str> {
    match video_model.trim().to_ascii_lowercase().as_str() {
        "" | "h3" => Ok("autodl"),
        "wan" => Ok("qianwen"),
        "seedance" => Err(AppError::new("config", "暂不支持 Seedance 模型类型")),
        _ => Err(AppError::new("config", "不支持的项目模型类型")),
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
            format!("千问 HappyWan 仅支持 480P、720P、1080P 分辨率：{trimmed}"),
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
                    format!("千问 HappyWan 宽高比不受支持：{trimmed}（可选 adaptive、21:9、16:9、4:3、1:1、3:4、9:16）"),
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
            format!("无法解析千问 HappyWan 分辨率与宽高比：{trimmed}"),
        ));
    };
    Ok((resolution, ratio))
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiProfile {
    pub id: String,
    pub name: String,
    #[serde(rename = "type", default = "default_platform_type")]
    pub platform_type: String,
    #[serde(default, alias = "baseUrl")]
    pub submit_url: String,
    #[serde(default)]
    pub query_url: String,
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
    pub has_authorization: bool,
}

impl Default for ApiProfile {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            platform_type: default_platform_type(),
            submit_url: String::new(),
            query_url: String::new(),
            resolutions: String::new(),
            default_seed: String::new(),
            model: String::new(),
            audio: true,
            watermark: false,
            has_authorization: false,
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Configuration {
    pub profiles: Vec<ApiProfile>,
    pub active_profile_id: String,
    #[serde(default)]
    pub active_profile_ids: HashMap<String, String>,
    #[serde(default = "default_resolution")]
    pub default_resolution: String,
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

impl Configuration {
    pub fn active_profile_id_for(&self, platform: &str) -> Option<&str> {
        let key = platform.trim().to_ascii_lowercase();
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
        None
    }

    pub fn normalize(mut self) -> Result<Self> {
        if self.profiles.is_empty() {
            self.active_profile_id.clear();
            self.active_profile_ids.clear();
            if self.default_resolution.is_empty() {
                self.default_resolution = default_resolution();
            }
            return Ok(self);
        }
        let mut ids = HashSet::new();
        let mut platforms_by_id: HashMap<String, String> = HashMap::new();
        for profile in &mut self.profiles {
            if profile.id != "legacy" && uuid::Uuid::parse_str(&profile.id).is_err() {
                return Err(AppError::new("config", "API 配置标识无效"));
            }
            if !ids.insert(profile.id.clone()) {
                return Err(AppError::new("config", "API 配置标识重复"));
            }
            profile.name = profile.name.trim().to_owned();
            profile.platform_type = profile.platform_type.trim().to_ascii_lowercase();
            if profile.platform_type.is_empty() {
                profile.platform_type = default_platform_type();
            }
            if !matches!(profile.platform_type.as_str(), "autodl" | "qianwen") {
                return Err(AppError::new(
                    "config",
                    "暂不支持的 API 类型，当前仅支持 AutoDL 与千问 HappyWan",
                ));
            }
            if profile.platform_type == "autodl" {
                migrate_legacy_endpoints(profile);
                profile.model.clear();
            } else {
                profile.model = profile.model.trim().to_owned();
                if profile.model.is_empty() {
                    return Err(AppError::new(
                        "config",
                        "请填写千问模型名称（如 happywan 或 happywan-prime）",
                    ));
                }
                if profile.model.chars().any(char::is_whitespace) {
                    return Err(AppError::new("config", "模型名称不能包含空白字符"));
                }
                profile.default_seed.clear();
            }
            profile.submit_url = profile.submit_url.trim().trim_end_matches('/').to_owned();
            profile.query_url = profile.query_url.trim().to_owned();
            profile.default_seed = profile.default_seed.trim().to_owned();
            validate_http_url(&profile.submit_url, "提交任务地址")?;
            let query = validate_http_url(
                &profile.query_url.replace("{task_id}", "task-id"),
                "查询任务地址",
            )?;
            if !profile.query_url.contains("{task_id}") && query.path().trim_matches('/').is_empty()
            {
                return Err(AppError::new(
                    "config",
                    "查询任务地址须包含 {task_id}，或指向可追加 task_id 的路径",
                ));
            }
            let resolutions = parse_resolutions_json(&profile.resolutions)?;
            if profile.platform_type == "qianwen" {
                for item in &resolutions {
                    parse_happywan_resolution(item)?;
                }
            }
            profile.resolutions = serde_json::to_string(&resolutions).unwrap_or_default();
            if profile.name.is_empty() {
                return Err(AppError::new("config", "请填写配置名称"));
            }
            if profile.platform_type == "autodl"
                && !profile.default_seed.is_empty()
                && profile.default_seed.parse::<i64>().is_err()
            {
                return Err(AppError::new("config", "默认 seed 须为整数，或留空"));
            }
            platforms_by_id.insert(profile.id.clone(), profile.platform_type.clone());
        }

        let mut normalized_active_ids: HashMap<String, String> = HashMap::new();
        for (platform, id) in &self.active_profile_ids {
            let key = platform.trim().to_ascii_lowercase();
            let id = id.trim();
            if id.is_empty() {
                continue;
            }
            let Some(actual_platform) = platforms_by_id.get(id) else {
                return Err(AppError::new("config", "请选择有效的默认 API 配置"));
            };
            if actual_platform != &key {
                return Err(AppError::new("config", "默认 API 配置与平台类型不匹配"));
            }
            normalized_active_ids.insert(key, id.to_owned());
        }
        if !self.active_profile_id.is_empty() {
            let Some(active_platform) = platforms_by_id.get(&self.active_profile_id) else {
                return Err(AppError::new("config", "请选择当前使用的 API 配置"));
            };
            normalized_active_ids
                .entry(active_platform.clone())
                .or_insert_with(|| self.active_profile_id.clone());
        } else if let Some(first_active) = normalized_active_ids
            .get("autodl")
            .or_else(|| normalized_active_ids.get("qianwen"))
            .cloned()
        {
            self.active_profile_id = first_active;
        } else {
            return Err(AppError::new("config", "请选择当前使用的 API 配置"));
        }
        for platform in ["autodl", "qianwen"] {
            if !normalized_active_ids.contains_key(platform) {
                if let Some(first) = self
                    .profiles
                    .iter()
                    .find(|profile| profile.platform_type == platform)
                {
                    normalized_active_ids.insert(platform.into(), first.id.clone());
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
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> Configuration {
        Configuration {
            profiles: vec![ApiProfile {
                id: "legacy".into(),
                name: " Default ".into(),
                platform_type: "autodl".into(),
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
        assert_eq!(normalized.active_profile_id_for("autodl"), Some("legacy"));
        let mut invalid = config();
        invalid.active_profile_id = "missing".into();
        assert!(invalid.normalize().is_err());
        let mut duplicate = config();
        duplicate.profiles.push(duplicate.profiles[0].clone());
        assert!(duplicate.normalize().is_err());

        let empty = Configuration {
            profiles: Vec::new(),
            active_profile_id: "deleted-profile".into(),
            active_profile_ids: HashMap::new(),
            default_resolution: default_resolution(),
        }
        .normalize()
        .unwrap();
        assert_eq!(empty.active_profile_id, "");
    }

    #[test]
    fn migrates_legacy_base_url_profiles() {
        let legacy = Configuration {
            profiles: vec![ApiProfile {
                id: "legacy".into(),
                name: "旧配置".into(),
                platform_type: String::new(),
                submit_url: "https://autodl.art/api/v1/comfyui/comfyui_workflow/minimax_h3_zm_u30"
                    .into(),
                query_url: String::new(),
                resolutions: String::new(),
                default_seed: String::new(),
                has_authorization: false,
                ..Default::default()
            }],
            active_profile_id: "legacy".into(),
            active_profile_ids: HashMap::new(),
            default_resolution: String::new(),
        }
        .normalize()
        .unwrap();
        let profile = &legacy.profiles[0];
        assert_eq!(profile.platform_type, "autodl");
        assert!(profile.query_url.contains("{task_id}"));
        assert!(profile.resolutions.contains("960p横"));
        assert_eq!(profile.default_seed, "548628410878779");
    }

    #[test]
    fn normalizes_qianwen_happywan_profiles_and_keeps_per_platform_defaults() {
        let wan_id = uuid::Uuid::new_v4().to_string();
        let mut cfg = config();
        cfg.profiles.push(ApiProfile {
            id: wan_id.clone(),
            name: " HappyWan ".into(),
            platform_type: "qianwen".into(),
            submit_url: "https://maas.qianwenaiapi.com/api/v1/services/aigc/video-generation/video-synthesis/".into(),
            query_url: "https://maas.qianwenaiapi.com/api/v1/tasks/{task_id}".into(),
            resolutions: r#"["720P横(16:9)","1080P竖(9:16)","720P自适应(adaptive)"]"#.into(),
            default_seed: "12345".into(),
            model: " happywan-prime ".into(),
            audio: true,
            watermark: false,
            has_authorization: false,
        });
        cfg.active_profile_ids
            .insert("qianwen".into(), wan_id.clone());

        let normalized = cfg.normalize().unwrap();
        assert_eq!(normalized.active_profile_id_for("autodl"), Some("legacy"));
        assert_eq!(
            normalized.active_profile_id_for("qianwen"),
            Some(wan_id.as_str())
        );
        let wan = normalized.profiles.iter().find(|p| p.id == wan_id).unwrap();
        assert_eq!(wan.model, "happywan-prime");
        assert_eq!(wan.default_seed, "");
        assert!(!wan.submit_url.ends_with('/'));

        // Reject missing model or invalid resolution for qianwen
        let mut no_model = normalized.clone();
        no_model.profiles[1].model.clear();
        assert!(no_model.normalize().is_err());

        let mut bad_res = normalized.clone();
        bad_res.profiles[1].resolutions = r#"["768p横"]"#.into();
        assert!(bad_res.normalize().is_err());
    }

    #[test]
    fn parses_happywan_resolutions_and_maps_project_models() {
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

        assert_eq!(platform_for_project_model("h3").unwrap(), "autodl");
        assert_eq!(platform_for_project_model("wan").unwrap(), "qianwen");
        assert!(platform_for_project_model("seedance").is_err());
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
}

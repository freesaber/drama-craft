use crate::storage::{AppError, Result};
use std::{fs, path::Path};

const AGENTS_TEMPLATE: &str = include_str!("../../resources/templates/AGENTS.md");
const OUTLINE_TEMPLATE: &str = include_str!("../../resources/templates/outline.md");
const CHARACTERS_TEMPLATE: &str = include_str!("../../resources/templates/characters.md");
const GUIDE_WAN: &str = include_str!("../../resources/templates/model-guides/wan.md");
const GUIDE_SEEDANCE: &str = include_str!("../../resources/templates/model-guides/seedance.md");
const GUIDE_H3: &str = include_str!("../../resources/templates/model-guides/h3.md");

fn load_template(data_dir: Option<&Path>, relative: &str, fallback: &str) -> String {
    if let Some(dir) = data_dir {
        let candidate = dir.join("templates").join(relative);
        if let Ok(meta) = fs::symlink_metadata(&candidate) {
            if !meta.file_type().is_symlink() && meta.is_file() {
                if let Ok(text) = fs::read_to_string(&candidate) {
                    if !text.trim().is_empty() {
                        return text;
                    }
                }
            }
        }
    }
    fallback.to_owned()
}

pub fn render_agents(
    data_dir: Option<&Path>,
    project_name: &str,
    character_dir: Option<&str>,
    voice_dir: Option<&str>,
    voice_catalog: &[String],
) -> String {
    let voice_text = voice_dir
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or("未配置（可使用项目内配音目录或稍后在设置中指定）");
    let char_text = character_dir
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or("未配置");
    let catalog_section = if voice_catalog.is_empty() {
        String::new()
    } else {
        let mut lines = vec!["#### 初始化时扫描到的音色文件样本".to_owned()];
        for file in voice_catalog.iter().take(60) {
            lines.push(format!("- `{file}`"));
        }
        if voice_catalog.len() > 60 {
            lines.push(format!(
                "- （其余 {} 个请直接查看声音目录）",
                voice_catalog.len() - 60
            ));
        }
        lines.join("\n")
    };
    load_template(data_dir, "AGENTS.md", AGENTS_TEMPLATE)
        .replace("{{PROJECT_NAME}}", project_name)
        .replace("{{VOICE_DIRECTORY}}", voice_text)
        .replace("{{CHARACTER_DIRECTORY}}", char_text)
        .replace("{{VOICE_CATALOG_SECTION}}", &catalog_section)
}

pub fn render_outline(data_dir: Option<&Path>, project_name: &str) -> String {
    load_template(data_dir, "outline.md", OUTLINE_TEMPLATE)
        .replace("{{PROJECT_NAME}}", project_name)
}

pub fn render_characters(data_dir: Option<&Path>, project_name: &str) -> String {
    load_template(data_dir, "characters.md", CHARACTERS_TEMPLATE)
        .replace("{{PROJECT_NAME}}", project_name)
}

pub fn model_guide(data_dir: Option<&Path>, family: &str) -> Result<String> {
    let key = family.trim().to_ascii_lowercase();
    match key.as_str() {
        "wan" | "happywan" => Ok(load_template(data_dir, "model-guides/wan.md", GUIDE_WAN)),
        "seedance" => Ok(load_template(
            data_dir,
            "model-guides/seedance.md",
            GUIDE_SEEDANCE,
        )),
        "h3" | "minimax" | "minimax-h3" => {
            Ok(load_template(data_dir, "model-guides/h3.md", GUIDE_H3))
        }
        _ => Err(AppError::new(
            "input",
            format!("未知模型参考卡片：{family}（可选 wan、seedance、h3）"),
        )),
    }
}

pub fn available_guides() -> &'static [&'static str] {
    &["wan", "seedance", "h3"]
}

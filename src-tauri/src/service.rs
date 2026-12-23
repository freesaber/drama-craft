use crate::{
    audio,
    episodes::{self, EpisodeManifest},
    ffmpeg,
    generation::{self, GenerationInput, GenerationRecord},
    prefs::{self, Preferences},
    settings::GenerationPolicy,
    storage::{self, AppError, Result},
    xiaoyunque,
};
use chrono::Local;
use serde::Serialize;
use std::{path::Path, time::Duration};

fn resolution_matches_aspect(res: &str, aspect: &str) -> bool {
    let aspect = aspect.trim().to_ascii_lowercase();
    if aspect.is_empty() {
        return true;
    }
    let lower = res.trim().to_ascii_lowercase();
    let has_exact_ratio = lower.contains(&format!("({aspect})"))
        || lower.contains(&format!("（{aspect}）"))
        || lower.contains(&format!("-{aspect}"));
    if has_exact_ratio {
        return true;
    }
    match aspect.as_str() {
        "16:9" | "横" | "landscape" => {
            res.contains('横')
                && !lower.contains("4:3")
                && !lower.contains("21:9")
                && !lower.contains("1:1")
        }
        "9:16" | "竖" | "portrait" => {
            res.contains('竖') && !lower.contains("3:4") && !lower.contains("1:1")
        }
        _ => false,
    }
}

fn resolution_height_rank(res: &str) -> u32 {
    let trimmed = res.trim();
    let digits: String = trimmed.chars().take_while(|c| c.is_ascii_digit()).collect();
    if !digits.is_empty() {
        if let Ok(n) = digits.parse::<u32>() {
            return n;
        }
    }
    u32::MAX / 2
}

pub fn pick_resolution_for_tier(
    resolutions: &[String],
    aspect_ratio: Option<&str>,
    tier: &str,
    explicit_override: Option<&str>,
    fallback: &str,
) -> String {
    if let Some(overridden) = explicit_override.map(str::trim).filter(|s| !s.is_empty()) {
        return overridden.to_owned();
    }
    if resolutions.is_empty() {
        return fallback.to_owned();
    }
    let matched: Vec<&String> = match aspect_ratio.map(str::trim).filter(|s| !s.is_empty()) {
        Some(aspect) => resolutions
            .iter()
            .filter(|res| resolution_matches_aspect(res, aspect))
            .collect(),
        None => Vec::new(),
    };
    let pool: Vec<&String> = if matched.is_empty() {
        resolutions.iter().collect()
    } else {
        matched
    };
    match tier {
        "final" => pool
            .iter()
            .max_by_key(|res| resolution_height_rank(res))
            .map(|s| (*s).clone())
            .unwrap_or_else(|| fallback.to_owned()),
        "draft" => pool
            .iter()
            .min_by_key(|res| resolution_height_rank(res))
            .map(|s| (*s).clone())
            .unwrap_or_else(|| fallback.to_owned()),
        _ => pool
            .first()
            .map(|s| (*s).clone())
            .unwrap_or_else(|| fallback.to_owned()),
    }
}

pub fn resolve_policy_for_episode(
    root: &Path,
    prefs: &Preferences,
    manifest: &EpisodeManifest,
) -> Result<GenerationPolicy> {
    let (meta, _) = storage::load_project(root)?;
    let (config, _) = prefs::resolved_generation_config(prefs);
    Ok(prefs::effective_policy(
        &config,
        meta.policy.as_ref(),
        manifest.policy.as_ref(),
    ))
}

#[derive(Clone, Debug, Default)]
pub struct SubmitVideoRequest {
    pub episode: String,
    pub shot_id: String,
    pub route: Option<String>,
    pub tier: String,
    pub resolution: Option<String>,
    pub duration: Option<i16>,
    pub prompt: Option<String>,
    pub seed: Option<i64>,
    pub task_mode: Option<String>,
    pub image_refs: Option<Vec<String>>,
    pub audio_refs: Option<Vec<String>>,
    pub enforce_guardrails: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitVideoResult {
    pub record: GenerationRecord,
    pub route_id: String,
    pub route_name: String,
    pub platform: String,
    pub model: String,
    pub tier: String,
}

pub async fn submit_video(
    root: &Path,
    prefs: &Preferences,
    req: SubmitVideoRequest,
) -> Result<SubmitVideoResult> {
    let shot_id = episodes::validate_shot_id(&req.shot_id)?;
    let (dir_name, manifest) = episodes::read_manifest(root, &req.episode)?;
    let policy = resolve_policy_for_episode(root, prefs, &manifest)?;
    let tier = match req.tier.trim().to_ascii_lowercase().as_str() {
        "draft" => "draft",
        "final" => "final",
        _ => "manual",
    };

    if req.enforce_guardrails {
        episodes::check_submission_guardrails(root, &dir_name, &shot_id, tier, &policy)?;
    }

    let shot = manifest.shots.iter().find(|s| s.id == shot_id);
    let route_selector = req
        .route
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            shot.map(|s| s.preferred_route.as_str())
                .filter(|s| !s.trim().is_empty())
        });
    let (gen_settings, profile) =
        prefs::resolve_generation_settings(prefs, route_selector, Some(&policy))?;

    let prompt = req
        .prompt
        .as_deref()
        .map(str::to_owned)
        .or_else(|| shot.map(|s| s.prompt.clone()))
        .unwrap_or_default();
    if prompt.trim().is_empty() {
        return Err(AppError::new(
            "input",
            format!("{shot_id} 缺少视频提示词，请传 --prompt/--prompt-file 或先写入 manifest.json"),
        ));
    }

    let duration = req
        .duration
        .or_else(|| shot.map(|s| s.duration))
        .unwrap_or(10);
    let (meta, _) = storage::load_project(root)?;
    let explicit_tier_resolution = match tier {
        "final" => manifest
            .policy
            .as_ref()
            .and_then(|p| p.final_resolution.as_deref())
            .or_else(|| {
                meta.policy
                    .as_ref()
                    .and_then(|p| p.final_resolution.as_deref())
            }),
        "draft" => manifest
            .policy
            .as_ref()
            .and_then(|p| p.draft_resolution.as_deref())
            .or_else(|| {
                meta.policy
                    .as_ref()
                    .and_then(|p| p.draft_resolution.as_deref())
            }),
        _ => None,
    };
    let shot_aspect = shot
        .map(|s| s.aspect_ratio.as_str())
        .filter(|s| !s.trim().is_empty());
    let resolution = req
        .resolution
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            let fallback = match tier {
                "final" => policy.final_resolution.as_str(),
                _ => policy.draft_resolution.as_str(),
            };
            pick_resolution_for_tier(
                &gen_settings.resolutions,
                shot_aspect,
                tier,
                explicit_tier_resolution,
                fallback,
            )
        });
    let task_mode = req
        .task_mode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            shot.map(|s| s.task_mode.clone())
                .filter(|s| !s.trim().is_empty())
        });
    let image_refs = req
        .image_refs
        .or_else(|| shot.map(|s| s.image_refs.clone()))
        .unwrap_or_default();
    let audio_refs = req
        .audio_refs
        .or_else(|| shot.map(|s| s.audio_refs.clone()))
        .unwrap_or_default();
    let seed = req.seed.or_else(|| {
        if profile.platform_type == "autodl" {
            profile.default_seed.trim().parse::<i64>().ok()
        } else {
            None
        }
    });

    let doc_rel = episodes::document_rel_path(&dir_name);
    let input = GenerationInput {
        document: doc_rel,
        shot_id: shot_id.clone(),
        prompt,
        duration,
        resolution,
        seed,
        image_refs,
        audio_refs,
        task_mode,
    };
    let record = match generation::submit_with_tier(root, &gen_settings, input, tier).await {
        Ok(record) => record,
        Err(err) => {
            if shot.is_some() {
                let _ = episodes::upsert_shot(
                    root,
                    &dir_name,
                    &shot_id,
                    episodes::ShotPatch {
                        status: Some("failed".into()),
                        ..Default::default()
                    },
                );
            }
            return Err(err);
        }
    };
    if record.local_file.is_some()
        || matches!(
            record.status.as_str(),
            "failed" | "cancelled" | "download_failed" | "error"
        )
    {
        let _ = episodes::sync_generation_to_manifest(root, &dir_name, &record, None);
    } else if shot.is_some() {
        let next_status = match tier {
            "final" => "upscaling",
            "draft" => "drafting",
            _ => "generating",
        };
        let _ = episodes::upsert_shot(
            root,
            &dir_name,
            &shot_id,
            episodes::ShotPatch {
                status: Some(next_status.into()),
                ..Default::default()
            },
        );
    }

    Ok(SubmitVideoResult {
        record,
        route_id: profile.id,
        route_name: profile.name,
        platform: profile.platform_type,
        model: profile.model,
        tier: tier.into(),
    })
}

pub async fn poll_task(
    root: &Path,
    prefs: &Preferences,
    task_id: &str,
    auto_frames: bool,
) -> Result<(GenerationRecord, Option<String>)> {
    let provider_info = generation::task_provider_full(root, task_id)?;
    let (profile_id, submit_url, provider_id) = match provider_info {
        Some((pid, url, prov)) => (Some(pid), Some(url), prov),
        None => (None, None, None),
    };
    let gen_settings = prefs::resolve_provider_for_task(
        prefs,
        profile_id.as_deref(),
        provider_id.as_deref(),
        submit_url.as_deref(),
    )?;
    let record = generation::poll(root, &gen_settings, task_id).await?;
    let mut contact_sheet = None;
    if let Some(selector) = episodes::episode_selector_from_document(&record.document) {
        if let Some(local_file) = record.local_file.as_deref() {
            if auto_frames {
                if let Ok(sheet) =
                    ffmpeg::extract_contact_sheet(root, &record.document, local_file, 3, 2, None)
                {
                    contact_sheet = Some(sheet);
                }
            }
        }
        let _ = episodes::sync_generation_to_manifest(
            root,
            selector,
            &record,
            contact_sheet.as_deref(),
        );
    }
    Ok((record, contact_sheet))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaitTasksResult {
    pub records: Vec<GenerationRecord>,
    pub contact_sheets: Vec<String>,
    pub pending_task_ids: Vec<String>,
    pub timed_out: bool,
    pub errors: Vec<String>,
}

pub async fn wait_tasks(
    root: &Path,
    prefs: &Preferences,
    episode: Option<&str>,
    explicit_tasks: &[String],
    timeout_secs: u64,
    interval_secs: u64,
    auto_frames: bool,
) -> Result<WaitTasksResult> {
    let mut task_ids: Vec<String> = explicit_tasks
        .iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    if task_ids.is_empty() {
        let records = if let Some(ep) = episode {
            let (dir_name, _) = episodes::resolve_episode_dir(root, ep)?;
            generation::list_by_document(root, &episodes::document_rel_path(&dir_name))?
        } else {
            generation::list_all(root, 200)?
        };
        task_ids = records
            .into_iter()
            .filter(|r| !generation::is_terminal_status(&r.status))
            .map(|r| r.task_id)
            .collect();
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(timeout_secs.max(1));
    let interval = Duration::from_secs(interval_secs.clamp(1, 30));
    let mut final_records = Vec::new();
    let mut pending: Vec<String> = task_ids;
    let mut contact_sheets = Vec::new();
    let mut errors = Vec::new();

    loop {
        let mut still_pending = Vec::new();
        for task_id in pending {
            match poll_task(root, prefs, &task_id, auto_frames).await {
                Ok((record, sheet)) => {
                    if let Some(s) = sheet {
                        contact_sheets.push(s);
                    }
                    if generation::is_terminal_status(&record.status) {
                        final_records.push(record);
                    } else {
                        still_pending.push(task_id);
                    }
                }
                Err(err) => {
                    errors.push(format!("{task_id}: {}", err.message));
                    still_pending.push(task_id);
                }
            }
        }
        pending = still_pending;
        if pending.is_empty() || std::time::Instant::now() >= deadline {
            break;
        }
        tokio::time::sleep(interval).await;
    }

    let timed_out = !pending.is_empty();
    Ok(WaitTasksResult {
        records: final_records,
        contact_sheets,
        pending_task_ids: pending,
        timed_out,
        errors,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeEpisodeResult {
    pub episode_dir: String,
    pub version: u32,
    pub file: String,
    pub clip_count: usize,
    pub manifest: EpisodeManifest,
}

pub fn merge_episode(
    root: &Path,
    episode: &str,
    explicit_videos: Option<&[String]>,
    note: &str,
) -> Result<MergeEpisodeResult> {
    let (dir_name, manifest) = episodes::read_manifest(root, episode)?;
    let (_, ep_dir) = episodes::resolve_episode_dir(root, &dir_name)?;
    let doc_rel = episodes::document_rel_path(&dir_name);
    let clips: Vec<String> = if let Some(list) = explicit_videos.filter(|v| !v.is_empty()) {
        list.iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect()
    } else {
        manifest
            .shots
            .iter()
            .filter(|s| s.status != "discarded")
            .filter_map(|s| s.selected_video.clone())
            .filter(|v| !v.trim().is_empty())
            .collect()
    };
    if clips.is_empty() {
        return Err(AppError::new(
            "input",
            "没有可合并的已选分镜视频，请先为各镜选定当前视频或显式传入视频列表",
        ));
    }
    let version = episodes::next_final_version(&manifest, &ep_dir);
    let now = Local::now();
    let timestamp = now.format("%Y%m%d-%H%M%S").to_string();
    let mut filename = format!("成片_{timestamp}.mp4");
    if ep_dir.join(&filename).exists() {
        filename = format!("成片_{timestamp}-{}.mp4", now.format("%3f"));
    }
    ffmpeg::concat_episode_videos(root, &doc_rel, &clips, &filename)?;
    let updated = episodes::record_final_export(root, &dir_name, version, &filename, note)?;
    Ok(MergeEpisodeResult {
        episode_dir: dir_name,
        version,
        file: filename,
        clip_count: clips.len(),
        manifest: updated,
    })
}

pub async fn check_balance(
    prefs: &Preferences,
    provider_selector: &str,
) -> Result<xiaoyunque::ProviderBalance> {
    let (config, provider_tokens) = prefs::resolved_generation_config(prefs);
    let provider = prefs::find_provider(&config, provider_selector)?;
    if !provider.platform.eq_ignore_ascii_case("xiaoyunque") {
        return Err(AppError::new("config", "当前仅小云雀平台支持查询积分余额"));
    }
    let token = provider_tokens
        .get(&provider.id)
        .map(String::as_str)
        .unwrap_or_default();
    xiaoyunque::query_credit_balance(&provider.base_url, token).await
}

pub async fn submit_audio(
    root: &Path,
    prefs: &Preferences,
    episode: &str,
    character_name: &str,
    text: &str,
    voice_ref: &str,
    route_selector: Option<&str>,
) -> Result<audio::AudioRecord> {
    let (dir_name, manifest) = episodes::read_manifest(root, episode)?;
    let policy = resolve_policy_for_episode(root, prefs, &manifest)?;
    let (settings, _) = prefs::resolve_audio_settings(prefs, route_selector, Some(&policy))?;
    let input = audio::AudioInput {
        document: episodes::document_rel_path(&dir_name),
        character_id: character_name.trim().to_owned(),
        character_name: character_name.trim().to_owned(),
        text: text.to_owned(),
        voice_ref: voice_ref.to_owned(),
        options: audio::AudioOptions::default(),
    };
    audio::submit(root, &settings, input).await
}

pub async fn poll_audio(
    root: &Path,
    prefs: &Preferences,
    task_id: &str,
) -> Result<audio::AudioRecord> {
    let binding = audio::task_provider(root, task_id)?;
    let (settings, _) =
        prefs::resolve_audio_settings(prefs, binding.as_ref().map(|(id, _)| id.as_str()), None)?;
    audio::poll(root, &settings, task_id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_route_resolutions_by_tier_and_aspect_ratio() {
        let xyq: Vec<String> = vec![
            "480p横(16:9)".into(),
            "720p横(16:9)".into(),
            "480p竖(9:16)".into(),
            "720p竖(9:16)".into(),
        ];
        assert_eq!(
            pick_resolution_for_tier(&xyq, Some("16:9"), "draft", None, "480p横(16:9)"),
            "480p横(16:9)"
        );
        assert_eq!(
            pick_resolution_for_tier(&xyq, Some("16:9"), "final", None, "1080p横(16:9)"),
            "720p横(16:9)"
        );
        assert_eq!(
            pick_resolution_for_tier(&xyq, Some("9:16"), "draft", None, "480p横(16:9)"),
            "480p竖(9:16)"
        );
        assert_eq!(
            pick_resolution_for_tier(&xyq, Some("9:16"), "final", None, "1080p横(16:9)"),
            "720p竖(9:16)"
        );
        // Explicit project/episode override still wins when set.
        assert_eq!(
            pick_resolution_for_tier(
                &xyq,
                Some("16:9"),
                "final",
                Some("720p(4:3)"),
                "1080p横(16:9)"
            ),
            "720p(4:3)"
        );

        let autodl: Vec<String> = vec![
            "480p横".into(),
            "480p竖".into(),
            "768p横".into(),
            "960p横".into(),
        ];
        assert_eq!(
            pick_resolution_for_tier(&autodl, Some("16:9"), "draft", None, "480p横"),
            "480p横"
        );
        assert_eq!(
            pick_resolution_for_tier(&autodl, Some("16:9"), "final", None, "1080p横"),
            "960p横"
        );
    }
}

use crate::{
    assets,
    blender::{self, ExportedBundle},
    db::{self, RenderJobRecord, TtsJobRecord},
    episodes::{self, EpisodeManifest},
    ffmpeg::{self, AudioTrackMix},
    prefs::{self, Preferences},
    render_worker_client,
    storage::{AppError, Result},
    tts, xiaoyunque,
};
use chrono::{Local, SecondsFormat};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::Path,
    sync::{atomic::AtomicBool, Arc},
};
use uuid::Uuid;

fn now_iso() -> String {
    Local::now().to_rfc3339_opts(SecondsFormat::Secs, false)
}

fn looks_like_audio_path(raw: &str) -> bool {
    let lower = raw.trim().to_ascii_lowercase();
    lower.contains('/')
        || lower.contains('\\')
        || lower.ends_with(".wav")
        || lower.ends_with(".mp3")
        || lower.ends_with(".flac")
        || lower.ends_with(".m4a")
        || lower.ends_with(".ogg")
}

fn resolve_character_voice(
    catalog: &assets::AssetCatalog,
    line: &episodes::DialogueLine,
) -> (String, String, Option<String>) {
    let mut ref_path = String::new();
    let mut voice_id = String::new();
    let mut route = None;
    if let Some(asset) = assets::find_asset(catalog, &line.character_id) {
        if let Some(v) = &asset.voice {
            ref_path = v.ref_path.trim().to_owned();
            voice_id = v.voice_id.trim().to_owned();
            route = (!v.route_id.trim().is_empty()).then(|| v.route_id.clone());
        }
    }
    if let Some(ov) = line
        .voice_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if looks_like_audio_path(ov) {
            ref_path = ov.to_owned();
        } else {
            voice_id = ov.to_owned();
        }
    }
    (ref_path, voice_id, route)
}

pub async fn synthesize_shot(
    root: &Path,
    prefs: &Preferences,
    episode: &str,
    shot_id: &str,
    line_id: Option<&str>,
    route_override: Option<&str>,
    force: bool,
) -> Result<Vec<TtsJobRecord>> {
    let (dir_name, manifest) = episodes::read_manifest(root, episode)?;
    let catalog = assets::read_assets(root)?;
    let shot = manifest
        .shots
        .iter()
        .find(|s| s.id == shot_id)
        .ok_or_else(|| AppError::new("input", format!("未找到分镜：{shot_id}")))?
        .clone();
    let targets: Vec<_> = shot
        .lines
        .iter()
        .filter(|l| line_id.is_none_or(|id| l.line_id == id))
        .cloned()
        .collect();
    if targets.is_empty() {
        return Err(AppError::new(
            "input",
            format!("分镜 {shot_id} 没有匹配的台词行"),
        ));
    }

    let mut out = Vec::new();
    for line in &targets {
        let (voice_ref, voice_id, asset_route) = resolve_character_voice(&catalog, line);
        let route_sel = route_override.or(asset_route.as_deref());
        let rec = tts::synthesize_line(
            root,
            prefs,
            tts::SynthesizeLineRequest {
                episode: &dir_name,
                shot_id,
                line,
                voice_ref: &voice_ref,
                voice_id: &voice_id,
                route_selector: route_sel,
                fps: shot.timing.fps,
                force,
            },
        )
        .await?;
        out.push(rec);
    }
    Ok(out)
}

pub async fn synthesize_episode(
    root: &Path,
    prefs: &Preferences,
    episode: &str,
    route_override: Option<&str>,
    force: bool,
) -> Result<Vec<TtsJobRecord>> {
    let (dir_name, manifest) = episodes::read_manifest(root, episode)?;
    let mut results = Vec::new();
    for shot in &manifest.shots {
        if shot.lines.is_empty() {
            continue;
        }
        let recs = synthesize_shot(
            root,
            prefs,
            &dir_name,
            &shot.id,
            None,
            route_override,
            force,
        )
        .await?;
        results.extend(recs);
    }
    Ok(results)
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitRenderRequest {
    pub episode: String,
    pub shot_id: String,
    /// `"assemble" | "local_workbench" | "local_eevee" | "bundle_export" | "http_worker"`
    pub backend: String,
    /// `"preview" | "final" | "assemble" | "bundle"`
    pub tier: Option<String>,
    /// `"workbench" | "eevee" | "cycles"`
    pub engine: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub samples: Option<u32>,
    /// `"mp4" | "png_sequence"`
    pub output_mode: Option<String>,
    pub route: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitRenderResult {
    pub record: RenderJobRecord,
    pub bundle: Option<ExportedBundle>,
}

pub async fn submit_render(
    root: &Path,
    prefs: &Preferences,
    data_dir: Option<&Path>,
    req: SubmitRenderRequest,
    cancel_flag: Option<Arc<AtomicBool>>,
) -> Result<SubmitRenderResult> {
    let (dir_name, manifest) = episodes::read_manifest(root, &req.episode)?;
    let (_, ep_dir) = episodes::resolve_episode_dir(root, &dir_name)?;
    let catalog = assets::read_assets(root)?;
    let shot = manifest
        .shots
        .iter()
        .find(|s| s.id == req.shot_id)
        .ok_or_else(|| AppError::new("input", format!("未找到分镜：{}", req.shot_id)))?
        .clone();

    let backend = req.backend.trim().to_ascii_lowercase();
    let tier = req
        .tier
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| match backend.as_str() {
            "assemble" => "assemble".into(),
            "bundle_export" => "bundle".into(),
            "http_worker" => "final".into(),
            _ => "preview".into(),
        });
    let engine = req
        .engine
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| match backend.as_str() {
            "local_workbench" => "workbench".into(),
            "local_eevee" => "eevee".into(),
            _ if tier == "final" => "cycles".into(),
            _ => "eevee".into(),
        });

    let is_final = tier == "final";
    let width = req.width.unwrap_or_else(|| {
        if is_final {
            prefs.blender.final_width
        } else {
            prefs.blender.preview_width
        }
    });
    let height = req.height.unwrap_or_else(|| {
        if is_final {
            prefs.blender.final_height
        } else {
            prefs.blender.preview_height
        }
    });
    let samples = req.samples.unwrap_or_else(|| {
        if is_final {
            prefs.blender.final_samples
        } else {
            prefs.blender.preview_samples
        }
    });
    let output_mode = req
        .output_mode
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| matches!(s.as_str(), "mp4" | "png_sequence"))
        .unwrap_or_else(|| {
            if is_final && matches!(backend.as_str(), "bundle_export" | "http_worker") {
                prefs.blender.final_output_mode.clone()
            } else {
                "mp4".into()
            }
        });

    let task_id = format!("rnd-{}", &Uuid::new_v4().simple().to_string()[..12]);
    let doc_rel = episodes::document_rel_path(&dir_name);
    let mode = if backend == "assemble" {
        "assemble"
    } else {
        "render"
    };
    let output_rel = if mode == "assemble" {
        format!("制作/{}_assembled.blend", shot.id)
    } else if output_mode == "png_sequence" {
        format!("制作/frames/{}_{}/frame_", shot.id, task_id)
    } else {
        format!("制作/{}_{}_{}.mp4", shot.id, tier, task_id)
    };
    let assemble_out_rel =
        (mode == "assemble").then(|| format!("制作/{}_assembled.blend", shot.id));

    let spec = blender::resolve_job_spec(
        root,
        &dir_name,
        &manifest,
        &shot,
        &catalog,
        &task_id,
        mode,
        &tier,
        &engine,
        width,
        height,
        samples,
        &output_mode,
        &output_rel,
        assemble_out_rel.as_deref(),
    )?;
    let job_spec_json = serde_json::to_string_pretty(&spec)?;
    let frame_start = spec.frame_start;
    let frame_end = spec.frame_end;
    let total_frames = frame_end.saturating_sub(frame_start) + 1;
    let stamp = now_iso();

    let mut record = RenderJobRecord {
        task_id: task_id.clone(),
        document: doc_rel,
        shot_id: shot.id.clone(),
        tier: tier.clone(),
        backend: backend.clone(),
        engine: engine.clone(),
        resolution: format!("{width}x{height}"),
        fps: spec.fps,
        samples,
        frame_start,
        frame_end,
        scene_file: shot.scene_asset_id.clone(),
        script_file: shot.custom_script.clone(),
        job_spec_json,
        status: "running".into(),
        progress_frame: 0,
        progress_total: total_frames,
        elapsed_ms: None,
        blender_version: None,
        remote_url: None,
        local_file: None,
        log_file: None,
        error: None,
        provider_id: None,
        profile_id: None,
        submit_url: None,
        created_at: stamp.clone(),
        started_at: Some(stamp.clone()),
        finished_at: None,
        updated_at: stamp,
    };

    match backend.as_str() {
        "bundle_export" => {
            let exported = blender::export_render_bundle(&ep_dir, data_dir, &spec)?;
            record.status = "exported".into();
            record.local_file = exported
                .archive_rel
                .clone()
                .or_else(|| Some(exported.bundle_dir_rel.clone()));
            record.finished_at = Some(now_iso());
            record.updated_at = now_iso();
            db::insert_render_job(root, &record)?;
            let _ = episodes::sync_render_to_manifest(root, &dir_name, &record);
            Ok(SubmitRenderResult {
                record,
                bundle: Some(exported),
            })
        }
        "http_worker" => {
            let route = prefs::resolve_render_route(prefs, req.route.as_deref())?;
            let exported = blender::export_render_bundle(&ep_dir, data_dir, &spec)?;
            let zip_rel = exported
                .archive_rel
                .as_deref()
                .ok_or_else(|| AppError::new("render", "打包渲染包 .zip 失败（请确认系统 tar.exe 可用）"))?;
            let zip_abs = ep_dir.join(zip_rel);
            let submitted =
                render_worker_client::submit_bundle(root, &route, &zip_abs, record).await?;
            Ok(SubmitRenderResult {
                record: submitted,
                bundle: Some(exported),
            })
        }
        "assemble" | "local_workbench" | "local_eevee" => {
            db::insert_render_job(root, &record)?;
            let script_path = blender::ensure_build_shot_script(&ep_dir, data_dir)?;
            let job_path = blender::write_job_json(&ep_dir, &spec)?;
            let root_owned = root.to_path_buf();
            let tid = task_id.clone();
            let res = blender::run_local_blender(
                &prefs.blender,
                &ep_dir,
                &script_path,
                &job_path,
                &spec.scene_file,
                &task_id,
                cancel_flag,
                |frame, total| {
                    let _ = db::update_render_progress(
                        &root_owned,
                        &tid,
                        "running",
                        frame,
                        total.max(total_frames),
                        &now_iso(),
                    );
                },
            );
            match res {
                Ok(outcome) => {
                    record.elapsed_ms = Some(outcome.elapsed_ms);
                    record.log_file = Some(outcome.log_rel);
                    record.blender_version = Some(outcome.version);
                    if output_mode == "png_sequence" && mode == "render" {
                        let frames_dir = ep_dir.join(format!("制作/frames/{}_{}", shot.id, task_id));
                        let mp4_rel = format!("制作/{}_{}_{}.mp4", shot.id, tier, task_id);
                        ffmpeg::encode_image_sequence(
                            &frames_dir,
                            "frame_%04d.png",
                            spec.fps,
                            spec.frame_start,
                            &ep_dir.join(&mp4_rel),
                        )?;
                        record.local_file = Some(mp4_rel);
                    } else {
                        record.local_file = Some(output_rel);
                    }
                    record.progress_frame = total_frames;
                    record.status = "completed".into();
                    record.finished_at = Some(now_iso());
                    record.updated_at = now_iso();
                    db::insert_render_job(root, &record)?;
                    let _ = episodes::sync_render_to_manifest(root, &dir_name, &record);
                    Ok(SubmitRenderResult {
                        record,
                        bundle: None,
                    })
                }
                Err(err) => {
                    record.status = if err.code == "cancelled" {
                        "cancelled".into()
                    } else {
                        "failed".into()
                    };
                    record.error = Some(err.message.clone());
                    record.log_file = Some(format!("制作/logs/{task_id}.log"));
                    record.finished_at = Some(now_iso());
                    record.updated_at = now_iso();
                    db::insert_render_job(root, &record)?;
                    let _ = episodes::sync_render_to_manifest(root, &dir_name, &record);
                    Err(err)
                }
            }
        }
        other => Err(AppError::new(
            "input",
            format!("未知渲染后端：{other}（可选 assemble / local_workbench / local_eevee / bundle_export / http_worker）"),
        )),
    }
}

pub fn import_rendered_video(
    root: &Path,
    episode: &str,
    shot_id: &str,
    source_path: &Path,
    tier: &str,
) -> Result<RenderJobRecord> {
    if !source_path.is_file() {
        return Err(AppError::new("media", "要导入的视频文件不存在"));
    }
    let (dir_name, manifest) = episodes::read_manifest(root, episode)?;
    let (_, ep_dir) = episodes::resolve_episode_dir(root, &dir_name)?;
    let shot = manifest
        .shots
        .iter()
        .find(|s| s.id == shot_id)
        .ok_or_else(|| AppError::new("input", format!("未找到分镜：{shot_id}")))?;
    let out_dir = ep_dir.join("制作");
    fs::create_dir_all(&out_dir)?;
    let task_id = format!("imp-{}", &Uuid::new_v4().simple().to_string()[..10]);
    let tier = if tier.trim().eq_ignore_ascii_case("preview") {
        "preview"
    } else {
        "final"
    };
    let filename = format!("{shot_id}_{tier}_{task_id}.mp4");
    let rel_path = format!("制作/{filename}");
    fs::copy(source_path, out_dir.join(&filename))?;
    let stamp = now_iso();
    let rec = RenderJobRecord {
        task_id,
        document: episodes::document_rel_path(&dir_name),
        shot_id: shot_id.to_owned(),
        tier: tier.to_owned(),
        backend: "import".into(),
        engine: "external".into(),
        resolution: format!(
            "{}x{}",
            manifest.defaults.final_width, manifest.defaults.final_height
        ),
        fps: shot.timing.fps,
        samples: 0,
        frame_start: shot.timing.frame_start,
        frame_end: shot.timing.frame_end,
        scene_file: shot.scene_asset_id.clone(),
        script_file: shot.custom_script.clone(),
        job_spec_json: "{}".into(),
        status: "imported".into(),
        progress_frame: shot.timing.frame_end,
        progress_total: shot.timing.frame_end,
        elapsed_ms: Some(0),
        blender_version: None,
        remote_url: None,
        local_file: Some(rel_path),
        log_file: None,
        error: None,
        provider_id: None,
        profile_id: None,
        submit_url: None,
        created_at: stamp.clone(),
        started_at: Some(stamp.clone()),
        finished_at: Some(stamp.clone()),
        updated_at: stamp,
    };
    db::insert_render_job(root, &rec)?;
    let _ = episodes::sync_render_to_manifest(root, &dir_name, &rec);
    Ok(rec)
}

pub fn mux_shot_dialogue(
    root: &Path,
    episode: &str,
    shot_id: &str,
    video_ref: Option<&str>,
) -> Result<String> {
    let (dir_name, manifest) = episodes::read_manifest(root, episode)?;
    let (_, ep_dir) = episodes::resolve_episode_dir(root, &dir_name)?;
    let doc_rel = episodes::document_rel_path(&dir_name);
    let shot = manifest
        .shots
        .iter()
        .find(|s| s.id == shot_id)
        .ok_or_else(|| AppError::new("input", format!("未找到分镜：{shot_id}")))?;
    let source = video_ref
        .filter(|s| !s.trim().is_empty())
        .or(shot.render.selected_video.as_deref())
        .ok_or_else(|| AppError::new("input", format!("{shot_id} 尚未选中渲染视频")))?;
    let tracks: Vec<AudioTrackMix> = shot
        .lines
        .iter()
        .filter_map(|l| {
            let af = l.audio_file.as_deref()?.trim();
            if af.is_empty() {
                return None;
            }
            Some(AudioTrackMix {
                path: ep_dir.join(af),
                start_offset_sec: l.start_offset_sec,
            })
        })
        .collect();
    if tracks.is_empty() {
        return Ok(source.to_owned());
    }
    let out_rel = format!("制作/{shot_id}_muxed.mp4");
    let result = ffmpeg::mux_shot_audio(root, &doc_rel, source, &tracks, &out_rel)?;
    let _ = episodes::upsert_shot(
        root,
        &dir_name,
        shot_id,
        episodes::ShotPatch {
            selected_video: Some(result.clone()),
            ..Default::default()
        },
    );
    Ok(result)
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
    auto_mux: bool,
) -> Result<MergeEpisodeResult> {
    let (dir_name, manifest) = episodes::read_manifest(root, episode)?;
    let (_, ep_dir) = episodes::resolve_episode_dir(root, &dir_name)?;
    let doc_rel = episodes::document_rel_path(&dir_name);
    let clips: Vec<String> = if let Some(list) = explicit_videos.filter(|v| !v.is_empty()) {
        let mut collected = Vec::new();
        for raw in list {
            let sel = raw.trim();
            if sel.is_empty() {
                continue;
            }
            if auto_mux && !sel.ends_with("_muxed.mp4") {
                if let Some(shot) = manifest.shots.iter().find(|s| {
                    s.render.selected_video.as_deref() == Some(sel)
                        && s.lines.iter().any(|l| l.audio_file.is_some())
                }) {
                    if let Ok(muxed) = mux_shot_dialogue(root, &dir_name, &shot.id, Some(sel)) {
                        collected.push(muxed);
                        continue;
                    }
                }
            }
            collected.push(sel.to_owned());
        }
        collected
    } else {
        let mut collected = Vec::new();
        for shot in &manifest.shots {
            if shot.status == "discarded" {
                continue;
            }
            let Some(sel) = shot.render.selected_video.as_deref() else {
                continue;
            };
            if sel.trim().is_empty() {
                continue;
            }
            if auto_mux
                && !sel.ends_with("_muxed.mp4")
                && shot.lines.iter().any(|l| l.audio_file.is_some())
            {
                if let Ok(muxed) = mux_shot_dialogue(root, &dir_name, &shot.id, Some(sel)) {
                    collected.push(muxed);
                    continue;
                }
            }
            collected.push(sel.to_owned());
        }
        collected
    };
    if clips.is_empty() {
        return Err(AppError::new(
            "input",
            "没有可合并的已选分镜视频，请先渲染或导入各镜视频",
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
    let (config, provider_tokens) = prefs::resolved_api_config(prefs);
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

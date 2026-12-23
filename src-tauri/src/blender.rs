use crate::{
    assets::{self, AssetCatalog},
    episodes::{self, EpisodeManifest, ShotManifest},
    settings::BlenderConfig,
    storage::{self, AppError, Result},
    templates,
};
use serde::{Deserialize, Serialize};
use std::{
    env,
    fs::{self, File},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlenderInfo {
    pub found: bool,
    pub executable_path: String,
    pub version: String,
    pub major: u32,
    pub minor: u32,
    pub source: String,
    pub warning: Option<String>,
    pub candidates: Vec<String>,
}

fn parse_version_numbers(version_output: &str) -> (String, u32, u32) {
    let first = version_output.lines().next().unwrap_or_default().trim();
    // Example: "Blender 3.6.18"
    let ver_str = first
        .split_whitespace()
        .find(|tok| tok.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .unwrap_or(first)
        .to_owned();
    let mut parts = ver_str.split('.');
    let major = parts
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    let minor = parts
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    (ver_str, major, minor)
}

pub fn probe_version(exe: &Path) -> Result<(String, u32, u32)> {
    let mut cmd = Command::new(exe);
    cmd.arg("--version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd
        .output()
        .map_err(|e| AppError::new("blender", format!("无法启动 Blender：{e}")))?;
    if !output.status.success() {
        return Err(AppError::new(
            "blender",
            format!("Blender 版本探测失败（{}）", output.status),
        ));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(parse_version_numbers(&stdout))
}

fn search_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(paths) = env::var_os("PATH") {
        for dir in env::split_paths(&paths) {
            for name in ["blender.exe", "blender"] {
                let p = dir.join(name);
                if p.is_file() {
                    out.push(p);
                }
            }
        }
    }
    #[cfg(windows)]
    {
        for root in [
            r"C:\Program Files\Blender Foundation",
            r"C:\Program Files (x86)\Blender Foundation",
            r"D:\Program Files\Blender Foundation",
            r"D:\Blender Foundation",
        ] {
            let root_path = Path::new(root);
            if let Ok(entries) = fs::read_dir(root_path) {
                for entry in entries.flatten() {
                    let exe = entry.path().join("blender.exe");
                    if exe.is_file() {
                        out.push(exe);
                    }
                }
            }
        }
        let steam = Path::new(r"C:\Program Files (x86)\Steam\steamapps\common\Blender\blender.exe");
        if steam.is_file() {
            out.push(steam.to_path_buf());
        }
    }
    #[cfg(not(windows))]
    {
        for p in ["/usr/bin/blender", "/usr/local/bin/blender"] {
            let path = Path::new(p);
            if path.is_file() {
                out.push(path.to_path_buf());
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

pub fn detect_blender(configured_path: &str) -> BlenderInfo {
    let candidates = search_candidates();
    let candidate_strs: Vec<String> = candidates
        .iter()
        .map(|p| storage::regular_path(p))
        .collect();

    let (chosen, source) = if let Ok(env_p) = env::var("DRAMACRAFT_BLENDER") {
        let trimmed = env_p.trim();
        let p = PathBuf::from(trimmed);
        if !trimmed.is_empty() && p.is_file() {
            (Some(p), "env".to_owned())
        } else {
            (None, "none".to_owned())
        }
    } else if !configured_path.trim().is_empty() {
        let p = PathBuf::from(configured_path.trim());
        if p.is_file() {
            (Some(p), "configured".to_owned())
        } else {
            (None, "missing_configured".to_owned())
        }
    } else {
        // Prefer 3.6.x LTS if multiple installations are present (safe on older OpenGL GPUs).
        let mut preferred: Option<PathBuf> = None;
        for c in &candidates {
            if c.to_string_lossy().contains("3.6") {
                preferred = Some(c.clone());
                break;
            }
        }
        let picked = preferred.or_else(|| candidates.first().cloned());
        let src = if picked.is_some() {
            "auto".to_owned()
        } else {
            "none".to_owned()
        };
        (picked, src)
    };

    let Some(exe) = chosen else {
        let warning = if source == "missing_configured" {
            Some("已配置的 blender.exe 路径不存在，请重新选择或清空以自动检测。".into())
        } else {
            Some("本机未检测到 Blender。若使用老显卡（如 Intel HD 4600），建议安装 Blender 3.6 LTS；云端渲染也可先用「导出渲染包」功能。".into())
        };
        return BlenderInfo {
            found: false,
            executable_path: configured_path.trim().to_owned(),
            version: String::new(),
            major: 0,
            minor: 0,
            source,
            warning,
            candidates: candidate_strs,
        };
    };

    let exe_str = storage::regular_path(&exe);
    match probe_version(&exe) {
        Ok((version, major, minor)) => {
            let warning = if major >= 4 {
                Some("当前为 Blender 4.x+：老核显（如 Intel HD 4600 / OpenGL 4.3）可能无法启动 GUI 或跑 EEVEE；建议本地改用 Blender 3.6 LTS，成品渲染交给云端 GPU。".into())
            } else {
                None
            };
            BlenderInfo {
                found: true,
                executable_path: exe_str,
                version,
                major,
                minor,
                source,
                warning,
                candidates: candidate_strs,
            }
        }
        Err(e) => BlenderInfo {
            found: false,
            executable_path: exe_str,
            version: String::new(),
            major: 0,
            minor: 0,
            source,
            warning: Some(e.message),
            candidates: candidate_strs,
        },
    }
}

pub fn require_blender(cfg: &BlenderConfig) -> Result<BlenderInfo> {
    let info = detect_blender(&cfg.executable_path);
    if !info.found {
        return Err(AppError::new(
            "blender",
            info.warning.unwrap_or_else(|| {
                "未找到可用 Blender 可执行文件，请在设置中指定 blender.exe 路径".into()
            }),
        ));
    }
    Ok(info)
}

pub fn open_in_blender(cfg: &BlenderConfig, target_path: &Path) -> Result<()> {
    let info = require_blender(cfg)?;
    if !target_path.is_file() {
        return Err(AppError::new("media", "目标资产文件在本机不存在"));
    }
    let ext = target_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut cmd = Command::new(&info.executable_path);
    if ext == "blend" {
        cmd.arg(target_path);
    } else if matches!(ext.as_str(), "glb" | "gltf" | "fbx" | "bvh" | "obj") {
        let importer = match ext.as_str() {
            "glb" | "gltf" => "bpy.ops.import_scene.gltf(filepath=p)",
            "fbx" => "bpy.ops.import_scene.fbx(filepath=p)",
            "bvh" => "bpy.ops.import_anim.bvh(filepath=p)",
            "obj" => "bpy.ops.wm.obj_import(filepath=p) if hasattr(bpy.ops.wm, 'obj_import') else bpy.ops.import_scene.obj(filepath=p)",
            _ => "",
        };
        let expr = format!(
            "import os, bpy; p = os.environ['DC_OPEN_ASSET']; bpy.ops.wm.read_factory_settings(use_empty=True); {importer}"
        );
        cmd.env("DC_OPEN_ASSET", storage::regular_path(target_path))
            .args(["--python-expr", &expr]);
    } else {
        return Err(AppError::new(
            "blender",
            format!("暂不支持直接用 Blender 打开 .{ext} 文件"),
        ));
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd.spawn()
        .map_err(|e| AppError::new("blender", format!("启动 Blender 失败：{e}")))?;
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobCastEntry {
    pub asset_id: String,
    pub name: String,
    pub asset_type: String,
    pub file: String,
    pub format: String,
    pub slot: String,
    pub position: [f64; 3],
    pub rotation_deg: [f64; 3],
    pub scale: [f64; 3],
    pub attach_to: Option<String>,
    pub motion_file: Option<String>,
    pub expression: String,
    pub visible: bool,
    pub rig: Option<assets::AssetRigConfig>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobLineEntry {
    pub line_id: String,
    pub character_id: String,
    pub speaker: String,
    pub start_offset_sec: f64,
    pub duration_sec: Option<f64>,
    pub audio_file: Option<String>,
    pub lip_sync_file: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotJobSpec {
    pub schema_version: u32,
    pub task_id: String,
    pub episode_id: String,
    pub shot_id: String,
    /// `"assemble" | "render" | "thumbnail"`
    pub mode: String,
    /// `"preview" | "final" | "assemble" | "bundle"`
    pub tier: String,
    /// `"workbench" | "eevee" | "cycles"`
    pub engine: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub samples: u32,
    pub frame_start: u32,
    pub frame_end: u32,
    /// `"mp4" | "png_sequence"`
    pub output_mode: String,
    pub output_path: String,
    pub assemble_blend_out: Option<String>,
    pub scene_file: String,
    pub custom_script: Option<String>,
    pub camera: episodes::CameraSpec,
    pub cast: Vec<JobCastEntry>,
    pub lines: Vec<JobLineEntry>,
}

pub fn resolve_job_spec(
    root: &Path,
    dir_name: &str,
    _manifest: &EpisodeManifest,
    shot: &ShotManifest,
    catalog: &AssetCatalog,
    task_id: &str,
    mode: &str,
    tier: &str,
    engine: &str,
    width: u32,
    height: u32,
    samples: u32,
    output_mode: &str,
    output_rel: &str,
    assemble_out_rel: Option<&str>,
) -> Result<ShotJobSpec> {
    let (_, ep_dir) = episodes::resolve_episode_dir(root, dir_name)?;
    let scene_file = if !shot.scene_asset_id.trim().is_empty() {
        let entry = assets::find_asset(catalog, &shot.scene_asset_id).ok_or_else(|| {
            AppError::new(
                "assets",
                format!(
                    "分镜 {} 引用的场景资产 {} 未在 assets.json 中登记",
                    shot.id, shot.scene_asset_id
                ),
            )
        })?;
        if entry.file.trim().is_empty() {
            return Err(AppError::new(
                "assets",
                format!(
                    "分镜 {} 引用的场景资产 {} 仅有三视图，尚未上传 3D 模型（.blend/.glb）",
                    shot.id, shot.scene_asset_id
                ),
            ));
        }
        storage::regular_path(&storage::safe_relative_path(
            root,
            &entry.file,
            true,
            false,
        )?)
    } else if let Some(assembled) = shot.render.assembled_blend.as_deref() {
        let full = ep_dir.join(assembled);
        if !full.is_file() {
            return Err(AppError::new(
                "blender",
                format!("已装配工程不存在：{assembled}"),
            ));
        }
        storage::regular_path(&full)
    } else {
        String::new()
    };

    let mut cast = Vec::new();
    for member in &shot.cast {
        let entry = assets::find_asset(catalog, &member.asset_id).ok_or_else(|| {
            AppError::new(
                "assets",
                format!(
                    "分镜 {} 引用的资产 {} 未在 assets.json 中登记",
                    shot.id, member.asset_id
                ),
            )
        })?;
        if entry.file.trim().is_empty() {
            return Err(AppError::new(
                "assets",
                format!(
                    "分镜 {} 引用的资产 {} 仅有三视图，尚未上传 3D 模型（.blend/.glb）",
                    shot.id, member.asset_id
                ),
            ));
        }
        let file = storage::regular_path(&storage::safe_relative_path(
            root,
            &entry.file,
            true,
            false,
        )?);
        let motion_file =
            if let Some(mid) = member.motion_asset_id.as_deref().filter(|s| !s.is_empty()) {
                let mot = assets::find_asset(catalog, mid).ok_or_else(|| {
                    AppError::new("assets", format!("动作资产 {mid} 未在 assets.json 中登记"))
                })?;
                Some(storage::regular_path(&storage::safe_relative_path(
                    root, &mot.file, true, false,
                )?))
            } else {
                None
            };
        cast.push(JobCastEntry {
            asset_id: entry.id.clone(),
            name: entry.name.clone(),
            asset_type: entry.asset_type.clone(),
            file,
            format: entry.format.clone(),
            slot: if member.slot.is_empty() {
                entry.id.clone()
            } else {
                member.slot.clone()
            },
            position: member.position,
            rotation_deg: member.rotation_deg,
            scale: member.scale,
            attach_to: member.attach_to.clone(),
            motion_file,
            expression: member.expression.clone(),
            visible: member.visible,
            rig: entry.rig.clone(),
        });
    }

    let custom_script = if let Some(sc) = shot.custom_script.as_deref().filter(|s| !s.is_empty()) {
        let ep_rel = format!(
            "{}/{}/{}",
            storage::EPISODES_DIR,
            dir_name,
            sc.replace('\\', "/")
        );
        let p = if root.join(sc).is_file() {
            storage::safe_relative_path(root, sc, true, false)?
        } else {
            storage::safe_relative_path(root, &ep_rel, true, false)?
        };
        Some(storage::regular_path(&p))
    } else {
        None
    };

    let lines = shot
        .lines
        .iter()
        .map(|l| JobLineEntry {
            line_id: l.line_id.clone(),
            character_id: l.character_id.clone(),
            speaker: l.speaker.clone(),
            start_offset_sec: l.start_offset_sec,
            duration_sec: l.duration_sec,
            audio_file: l
                .audio_file
                .as_deref()
                .map(|a| storage::regular_path(&ep_dir.join(a))),
            lip_sync_file: l
                .lip_sync_file
                .as_deref()
                .map(|ls| storage::regular_path(&ep_dir.join(ls))),
        })
        .collect();

    Ok(ShotJobSpec {
        schema_version: 1,
        task_id: task_id.to_owned(),
        episode_id: _manifest.episode_id.clone(),
        shot_id: shot.id.clone(),
        mode: mode.to_owned(),
        tier: tier.to_owned(),
        engine: engine.to_owned(),
        width,
        height,
        fps: shot.timing.fps.max(1),
        samples,
        frame_start: shot.timing.frame_start.max(1),
        frame_end: shot.timing.frame_end.max(shot.timing.frame_start.max(1)),
        output_mode: output_mode.to_owned(),
        output_path: storage::regular_path(&ep_dir.join(output_rel)),
        assemble_blend_out: assemble_out_rel.map(|r| storage::regular_path(&ep_dir.join(r))),
        scene_file,
        custom_script,
        camera: shot.camera.clone(),
        cast,
        lines,
    })
}

pub fn ensure_build_shot_script(ep_dir: &Path, data_dir: Option<&Path>) -> Result<PathBuf> {
    let scripts_dir = ep_dir.join("脚本");
    fs::create_dir_all(&scripts_dir)?;
    let target = scripts_dir.join("build_shot.py");
    let content = templates::blender_build_shot_script(data_dir);
    storage::atomic_write(&target, content.as_bytes(), false)?;
    Ok(target)
}

pub fn write_job_json(ep_dir: &Path, spec: &ShotJobSpec) -> Result<PathBuf> {
    let scripts_dir = ep_dir.join("脚本");
    fs::create_dir_all(&scripts_dir)?;
    let path = scripts_dir.join(format!("{}_{}_job.json", spec.shot_id, spec.task_id));
    storage::atomic_write(&path, &serde_json::to_vec_pretty(spec)?, false)?;
    Ok(path)
}

pub struct LocalRunOutcome {
    pub elapsed_ms: u64,
    pub log_rel: String,
    pub version: String,
}

pub fn run_local_blender(
    cfg: &BlenderConfig,
    ep_dir: &Path,
    script_path: &Path,
    job_path: &Path,
    scene_file: &str,
    task_id: &str,
    cancel: Option<Arc<AtomicBool>>,
    mut on_progress: impl FnMut(u32, u32),
) -> Result<LocalRunOutcome> {
    let info = require_blender(cfg)?;
    let logs_dir = ep_dir.join("制作").join("logs");
    fs::create_dir_all(&logs_dir)?;
    let log_path = logs_dir.join(format!("{task_id}.log"));
    let log_rel = format!("制作/logs/{task_id}.log");
    let mut log_file = File::create(&log_path)?;

    let mut cmd = Command::new(&info.executable_path);
    cmd.arg("--background");
    if !scene_file.trim().is_empty() && Path::new(scene_file).is_file() {
        cmd.arg(scene_file);
    }
    cmd.args(["--python-exit-code", "1"])
        .arg("--python")
        .arg(script_path)
        .args(["--", "--job"])
        .arg(job_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let started = Instant::now();
    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::new("blender", format!("启动 Blender 后台任务失败：{e}")))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let stderr_handle = std::thread::spawn(move || {
        let mut buf = String::new();
        if let Some(se) = stderr {
            let reader = BufReader::new(se);
            for line in reader.lines().map_while(std::result::Result::ok) {
                buf.push_str(&line);
                buf.push('\n');
            }
        }
        buf
    });

    let mut cancelled = false;
    if let Some(so) = stdout {
        let reader = BufReader::new(so);
        for line in reader.lines().map_while(std::result::Result::ok) {
            let _ = writeln!(log_file, "{line}");
            if let Some(json_part) = line.strip_prefix("@@DC_PROGRESS ") {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(json_part.trim()) {
                    let f = v.get("frame").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                    let total = v.get("total").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                    on_progress(f, total);
                }
            }
            if cancel
                .as_ref()
                .is_some_and(|flag| flag.load(Ordering::Relaxed))
            {
                let _ = child.kill();
                cancelled = true;
                break;
            }
        }
    }

    let status = loop {
        if cancel
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
        {
            let _ = child.kill();
            cancelled = true;
        }
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => std::thread::sleep(Duration::from_millis(120)),
            Err(e) => {
                return Err(AppError::new(
                    "blender",
                    format!("等待 Blender 退出失败：{e}"),
                ))
            }
        }
    };

    if let Ok(se_text) = stderr_handle.join() {
        if !se_text.is_empty() {
            let _ = writeln!(log_file, "\n--- STDERR ---\n{se_text}");
        }
    }

    let elapsed_ms = started.elapsed().as_millis() as u64;
    if cancelled {
        return Err(AppError::new("cancelled", "渲染任务已取消"));
    }
    if !status.success() {
        return Err(AppError::new(
            "blender",
            format!("Blender 后台执行失败（{status}），请查看日志 {log_rel}"),
        ));
    }
    Ok(LocalRunOutcome {
        elapsed_ms,
        log_rel,
        version: info.version,
    })
}

fn copy_into_bundle(src: &str, bundle_dir: &Path, sub: &str) -> Result<Option<String>> {
    if src.trim().is_empty() {
        return Ok(None);
    }
    let path = Path::new(src);
    if !path.is_file() {
        return Ok(None);
    }
    let dir = bundle_dir.join(sub);
    fs::create_dir_all(&dir)?;
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| AppError::new("io", "文件名无效"))?;
    let mut target_name = name.to_owned();
    let mut target = dir.join(&target_name);
    let mut idx = 1_u32;
    while target.exists() {
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("asset");
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
        target_name = if ext.is_empty() {
            format!("{stem}_{idx}")
        } else {
            format!("{stem}_{idx}.{ext}")
        };
        target = dir.join(&target_name);
        idx += 1;
    }
    fs::copy(path, &target)?;
    Ok(Some(format!("{sub}/{target_name}")))
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportedBundle {
    pub bundle_dir_rel: String,
    pub archive_rel: Option<String>,
    pub absolute_path: String,
}

/// Package a self-contained cloud render bundle (`.zip` via Windows `tar.exe` when available)
/// so it can be uploaded to ANY manually started GPU instance (AutoDL / RunPod / vast.ai / etc.).
pub fn export_render_bundle(
    ep_dir: &Path,
    data_dir: Option<&Path>,
    spec: &ShotJobSpec,
) -> Result<ExportedBundle> {
    let bundles_root = ep_dir.join("制作").join("bundles");
    let bundle_name = format!("{}_{}", spec.shot_id, spec.task_id);
    let bundle_dir = bundles_root.join(&bundle_name);
    if bundle_dir.exists() {
        let _ = fs::remove_dir_all(&bundle_dir);
    }
    fs::create_dir_all(&bundle_dir)?;

    let mut portable = spec.clone();
    portable.mode = "render".into();
    portable.output_path = if spec.output_mode == "png_sequence" {
        "out/frames/frame_".into()
    } else {
        format!("out/{}_{}.mp4", spec.shot_id, spec.task_id)
    };
    portable.assemble_blend_out = None;

    if let Some(rel) = copy_into_bundle(&spec.scene_file, &bundle_dir, "assets/scene")? {
        portable.scene_file = rel;
    }
    for member in &mut portable.cast {
        if let Some(rel) = copy_into_bundle(&member.file, &bundle_dir, "assets/cast")? {
            member.file = rel;
        }
        if let Some(mot) = member.motion_file.as_deref() {
            if let Some(rel) = copy_into_bundle(mot, &bundle_dir, "assets/motions")? {
                member.motion_file = Some(rel);
            }
        }
    }
    if let Some(sc) = portable.custom_script.as_deref() {
        if let Some(rel) = copy_into_bundle(sc, &bundle_dir, "scripts")? {
            portable.custom_script = Some(rel);
        }
    }
    for line in &mut portable.lines {
        if let Some(af) = line.audio_file.as_deref() {
            if let Some(rel) = copy_into_bundle(af, &bundle_dir, "audio")? {
                line.audio_file = Some(rel);
            }
        }
        if let Some(ls) = line.lip_sync_file.as_deref() {
            if let Some(rel) = copy_into_bundle(ls, &bundle_dir, "lipsync")? {
                line.lip_sync_file = Some(rel);
            }
        }
    }

    let script_content = templates::blender_build_shot_script(data_dir);
    storage::atomic_write(
        &bundle_dir.join("build_shot.py"),
        script_content.as_bytes(),
        false,
    )?;
    storage::atomic_write(
        &bundle_dir.join("job.json"),
        &serde_json::to_vec_pretty(&portable)?,
        false,
    )?;

    let render_sh = format!(
        "#!/usr/bin/env bash\n\
         set -euo pipefail\n\
         cd \"$(dirname \"$0\")\"\n\
         mkdir -p out\n\
         BLENDER_BIN=\"${{BLENDER_BIN:-blender}}\"\n\
         if [[ \"{engine}\" == \"eevee\" ]]; then\n\
           xvfb-run -a \"$BLENDER_BIN\" --background --python-exit-code 1 --python build_shot.py -- --job job.json\n\
         else\n\
           \"$BLENDER_BIN\" --background --python-exit-code 1 --python build_shot.py -- --job job.json\n\
         fi\n\
         echo \"DONE -> out/\"\n",
        engine = portable.engine
    );
    storage::atomic_write(&bundle_dir.join("render.sh"), render_sh.as_bytes(), false)?;

    let render_bat = "@echo off\r\ncd /d %~dp0\r\nmkdir out 2>nul\r\nblender --background --python-exit-code 1 --python build_shot.py -- --job job.json\r\n";
    storage::atomic_write(&bundle_dir.join("render.bat"), render_bat.as_bytes(), false)?;

    let readme = format!(
        "DramaCraft 渲染包：{bundle_name}\n\
         推荐 Blender 版本：3.6 LTS\n\
         引擎：{engine} | 分辨率：{w}x{h} | 帧率：{fps} | 帧范围：{fs}-{fe} | 采样：{samples}\n\n\
         使用方法（任意手动开机的 Linux GPU 实例，如 AutoDL / RunPod 等）：\n\
         1. 上传并解压本压缩包到实例目录\n\
         2. 运行：chmod +x render.sh && bash render.sh\n\
            （Cycles CUDA/OptiX 无需虚拟显示器；EEVEE 默认用 xvfb-run）\n\
         3. 将 out/ 下渲染好的 MP4 下载回本机，在 DramaCraft 分镜卡片点击「导入渲染结果」即可。\n",
        engine = portable.engine,
        w = portable.width,
        h = portable.height,
        fps = portable.fps,
        fs = portable.frame_start,
        fe = portable.frame_end,
        samples = portable.samples
    );
    storage::atomic_write(&bundle_dir.join("README.txt"), readme.as_bytes(), false)?;

    let zip_path = bundles_root.join(format!("{bundle_name}.zip"));
    let mut tar_cmd = Command::new("tar");
    tar_cmd
        .args(["-a", "-cf"])
        .arg(&zip_path)
        .arg("-C")
        .arg(&bundle_dir)
        .arg(".");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        tar_cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let archive_rel = match tar_cmd.status() {
        Ok(st) if st.success() && zip_path.is_file() => {
            Some(format!("制作/bundles/{bundle_name}.zip"))
        }
        _ => None,
    };

    let absolute_path = archive_rel
        .as_deref()
        .map(|_| storage::regular_path(&zip_path))
        .unwrap_or_else(|| storage::regular_path(&bundle_dir));

    Ok(ExportedBundle {
        bundle_dir_rel: format!("制作/bundles/{bundle_name}"),
        archive_rel,
        absolute_path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_blender_version_output() {
        let (ver, maj, min) = parse_version_numbers("Blender 3.6.18\n\tbuild date: 2024-11-18\n");
        assert_eq!(ver, "3.6.18");
        assert_eq!(maj, 3);
        assert_eq!(min, 6);
    }

    #[test]
    fn exports_portable_render_bundle_with_scripts() {
        let dir = tempfile::tempdir().unwrap();
        let ep_dir = dir.path();
        fs::create_dir_all(ep_dir.join("assets")).unwrap();
        let scene = ep_dir.join("assets/hall.blend");
        fs::write(&scene, b"fakeblend").unwrap();
        let spec = ShotJobSpec {
            schema_version: 1,
            task_id: "t1".into(),
            episode_id: "0001".into(),
            shot_id: "S0001".into(),
            mode: "render".into(),
            tier: "final".into(),
            engine: "cycles".into(),
            width: 1920,
            height: 1080,
            fps: 24,
            samples: 64,
            frame_start: 1,
            frame_end: 48,
            output_mode: "mp4".into(),
            output_path: storage::regular_path(&ep_dir.join("制作/out.mp4")),
            assemble_blend_out: None,
            scene_file: storage::regular_path(&scene),
            custom_script: None,
            camera: episodes::CameraSpec::default(),
            cast: vec![],
            lines: vec![],
        };
        let exported = export_render_bundle(ep_dir, None, &spec).unwrap();
        let bdir = ep_dir.join(&exported.bundle_dir_rel);
        assert!(bdir.join("build_shot.py").is_file());
        assert!(bdir.join("job.json").is_file());
        assert!(bdir.join("render.sh").is_file());
        assert!(bdir.join("assets/scene/hall.blend").is_file());
    }
}

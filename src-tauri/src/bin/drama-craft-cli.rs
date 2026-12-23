use drama_craft_lib::{
    assets::{self, AssetEntry},
    blender, db,
    episodes::{self, ShotPatch},
    ffmpeg, prefs, render_worker_client, service,
    storage::{self, AppError, Result},
    tts,
};
use serde_json::json;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

const HELP_TEXT: &str = r#"drama-craft-cli — DramaCraft v3 (Blender 3.6 + TTS) 本地智能体 CLI（输出 JSON）

全局选项：
  --project <path>      指定项目目录（默认从当前目录向上查找 .drama-craft/project.json）
  --data-dir <path>     指定应用数据目录（覆盖 DRAMACRAFT_DATA_DIR 与默认路径）

命令：
  help                                    显示本帮助
  project info                            查看项目元数据
  project init --parent <dir> --name <n> [--voices <dir>] [--characters <dir>]
  models list                             列出已配置平台（不含密钥）、TTS/渲染路由与 Blender 状态
  provider balance --provider <id|name>   查询小云雀积分余额
  blender detect                          自动探测本机 Blender 路径与版本
  blender open <rel_path>                 使用配置好的 Blender 打开项目内 3D 资产
  asset list [--type <t>]                 列出 assets.json 3D 资产
  asset upsert --json-file <file>         新增/更新资产记录
  episode list                            列出全部分集
  episode init <id> <title>               初始化分集独立目录与 manifest.json
  episode status <id>                     查看分集状态与任务统计
  shot upsert --episode <id> (--shot <S> [字段选项] | --json-file <file>)
  shot history --episode <id> --shot <S>  查看单镜渲染历史
  tts submit --episode <id> --shot <S> [--line <L>] [--route <id|name>] [--force]
  tts batch --episode <id> [--route <id|name>] [--force]
  tts import --episode <id> --shot <S> --line <L> --file <path>
  render submit --episode <id> --shot <S>
                --backend <assemble|local_workbench|local_eevee|bundle_export|http_worker>
                [--tier <preview|final|assemble|bundle>] [--engine <workbench|eevee|cycles>]
                [--width <w>] [--height <h>] [--samples <n>]
                [--output-mode <mp4|png_sequence>] [--route <id|name>]
  render poll --task <task_id>            轮询远端 HTTP Worker 渲染任务
  render import --episode <id> --shot <S> --file <mp4> [--tier <preview|final>]
  video mux --episode <id> --shot <S> [--video <ref>]
  video trim --episode <id> --video <ref> --start <sec> --end <sec>
  video merge --episode <id> [--videos <ref1,ref2>] [--note <text>] [--no-mux]
"#;

struct ParsedArgs {
    project: Option<String>,
    data_dir: Option<String>,
    positionals: Vec<String>,
    flags: Vec<(String, String)>,
    bool_flags: Vec<String>,
}

fn parse_args(raw: Vec<String>) -> Result<ParsedArgs> {
    let mut parsed = ParsedArgs {
        project: None,
        data_dir: None,
        positionals: Vec::new(),
        flags: Vec::new(),
        bool_flags: Vec::new(),
    };
    let value_flags = [
        "--project",
        "--data-dir",
        "--parent",
        "--name",
        "--voices",
        "--characters",
        "--provider",
        "--type",
        "--episode",
        "--shot",
        "--line",
        "--json-file",
        "--title",
        "--status",
        "--summary",
        "--scene",
        "--script",
        "--route",
        "--backend",
        "--tier",
        "--engine",
        "--width",
        "--height",
        "--samples",
        "--output-mode",
        "--task",
        "--file",
        "--video",
        "--videos",
        "--start",
        "--end",
        "--note",
        "--review-status",
        "--review-note",
    ];
    let mut i = 0;
    while i < raw.len() {
        let arg = &raw[i];
        if arg == "-h" || arg == "--help" {
            parsed.bool_flags.push("--help".into());
            i += 1;
            continue;
        }
        if let Some((k, v)) = arg.split_once('=') {
            if k == "--project" {
                parsed.project = Some(v.to_owned());
            } else if k == "--data-dir" {
                parsed.data_dir = Some(v.to_owned());
            } else {
                parsed.flags.push((k.to_owned(), v.to_owned()));
            }
            i += 1;
            continue;
        }
        if value_flags.contains(&arg.as_str()) {
            let Some(val) = raw.get(i + 1) else {
                return Err(AppError::new("input", format!("参数 {arg} 缺少取值")));
            };
            if arg == "--project" {
                parsed.project = Some(val.clone());
            } else if arg == "--data-dir" {
                parsed.data_dir = Some(val.clone());
            } else {
                parsed.flags.push((arg.clone(), val.clone()));
            }
            i += 2;
            continue;
        }
        if arg.starts_with("--") {
            parsed.bool_flags.push(arg.clone());
            i += 1;
            continue;
        }
        parsed.positionals.push(arg.clone());
        i += 1;
    }
    Ok(parsed)
}

impl ParsedArgs {
    fn get(&self, key: &str) -> Option<&str> {
        self.flags
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    fn has(&self, key: &str) -> bool {
        self.bool_flags.iter().any(|k| k == key)
    }

    fn require(&self, key: &str) -> Result<&str> {
        self.get(key)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| AppError::new("input", format!("缺少必填参数 {key}")))
    }

    fn pos(&self, index: usize, label: &str) -> Result<&str> {
        self.positionals
            .get(index)
            .map(String::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| AppError::new("input", format!("缺少参数：{label}")))
    }
}

fn resolve_data_dir(args: &ParsedArgs) -> Result<PathBuf> {
    if let Some(custom) = args.data_dir.as_deref() {
        return Ok(PathBuf::from(custom));
    }
    prefs::default_data_dir()
}

fn resolve_project(args: &ParsedArgs) -> Result<PathBuf> {
    if let Some(explicit) = args.project.as_deref() {
        let root = storage::canonical_directory(Path::new(explicit))?;
        let _ = storage::load_project(&root)?;
        return Ok(root);
    }
    let cwd = env::current_dir()?;
    storage::discover_project_root(&cwd)
}

fn print_ok(data: impl serde::Serialize) {
    let payload = json!({ "ok": true, "data": data });
    println!(
        "{}",
        serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{\"ok\":true}".into())
    );
}

fn print_err(err: &AppError) {
    let payload = json!({ "ok": false, "error": { "code": err.code, "message": err.message } });
    eprintln!(
        "{}",
        serde_json::to_string_pretty(&payload).unwrap_or_else(|_| {
            "{\"ok\":false,\"error\":{\"code\":\"error\",\"message\":\"unknown\"}}".into()
        })
    );
}

async fn dispatch(args: ParsedArgs) -> Result<()> {
    if args.has("--help") || args.positionals.is_empty() || args.positionals[0] == "help" {
        println!("{HELP_TEXT}");
        return Ok(());
    }
    let data_dir = resolve_data_dir(&args)?;
    let cmd = args.positionals[0].as_str();
    let sub = args.positionals.get(1).map(String::as_str).unwrap_or("");

    match (cmd, sub) {
        ("project", "info") => {
            let root = resolve_project(&args)?;
            let (meta, warning) = storage::load_project(&root)?;
            print_ok(json!({
                "root": storage::regular_path(&root),
                "metadata": meta,
                "warning": warning,
            }));
        }
        ("project", "init") => {
            let parent = args.require("--parent")?;
            let name = args.require("--name")?;
            let voices = args.get("--voices").map(Path::new);
            let chars = args.get("--characters").map(Path::new);
            let root =
                storage::create_project(Path::new(parent), name, chars, voices, Some(&data_dir))?;
            let (meta, _) = storage::load_project(&root)?;
            print_ok(json!({
                "root": storage::regular_path(&root),
                "metadata": meta,
            }));
        }
        ("models", "list") => {
            let p = prefs::read_prefs_in(&data_dir)?;
            let mut catalog = serde_json::to_value(prefs::model_catalog(&p))?;
            let b_info = blender::detect_blender(&p.blender.executable_path);
            if let Some(obj) = catalog.as_object_mut() {
                obj.insert("blenderStatus".into(), serde_json::to_value(b_info)?);
            }
            print_ok(catalog);
        }
        ("provider", "balance") => {
            let provider = args.require("--provider")?;
            let p = prefs::read_prefs_in(&data_dir)?;
            let balance = service::check_balance(&p, provider).await?;
            print_ok(balance);
        }
        ("blender", "detect") => {
            let p = prefs::read_prefs_in(&data_dir)?;
            print_ok(blender::detect_blender(&p.blender.executable_path));
        }
        ("blender", "open") => {
            let root = resolve_project(&args)?;
            let rel = args.pos(2, "资产相对路径")?;
            let p = prefs::read_prefs_in(&data_dir)?;
            let target = storage::safe_relative_path(&root, rel, true, false)?;
            blender::open_in_blender(&p.blender, &target)?;
            print_ok(json!({ "opened": storage::regular_path(&target) }));
        }
        ("asset", "list") => {
            let root = resolve_project(&args)?;
            let mut cat = assets::read_assets(&root)?;
            if let Some(t) = args.get("--type") {
                cat.assets
                    .retain(|a| a.asset_type.eq_ignore_ascii_case(t.trim()));
            }
            print_ok(cat);
        }
        ("asset", "upsert") => {
            let root = resolve_project(&args)?;
            let file = args.require("--json-file")?;
            let raw = fs::read_to_string(file)?;
            let val: serde_json::Value = serde_json::from_str(&raw)?;
            let cat = if let Some(arr) = val.as_array() {
                let mut last = assets::read_assets(&root)?;
                for item in arr {
                    let entry: AssetEntry = serde_json::from_value(item.clone())?;
                    last = assets::upsert_asset(&root, entry)?;
                }
                last
            } else {
                let entry: AssetEntry = serde_json::from_value(val)?;
                assets::upsert_asset(&root, entry)?
            };
            print_ok(cat);
        }
        ("episode", "list") => {
            let root = resolve_project(&args)?;
            print_ok(episodes::list_episodes(&root)?);
        }
        ("episode", "init") => {
            let root = resolve_project(&args)?;
            let id = args.pos(2, "分集编号")?;
            let title = args.pos(3, "分集标题")?;
            print_ok(episodes::init_episode(&root, id, title)?);
        }
        ("episode", "status") => {
            let root = resolve_project(&args)?;
            let id = args.pos(2, "分集编号或目录名")?;
            let detail = episodes::load_episode(&root, id)?;
            print_ok(detail);
        }
        ("shot", "upsert") => {
            let root = resolve_project(&args)?;
            let ep = args.require("--episode")?;
            if let Some(json_file) = args.get("--json-file") {
                let raw = fs::read_to_string(json_file)?;
                let value: serde_json::Value = serde_json::from_str(&raw)?;
                if let Some(arr) = value.as_array() {
                    let mut last = None;
                    for item in arr {
                        let shot_id = item
                            .get("id")
                            .and_then(|v| v.as_str())
                            .ok_or_else(|| AppError::new("input", "JSON 数组元素缺少 id 字段"))?;
                        let patch: ShotPatch = serde_json::from_value(item.clone())?;
                        last = Some(episodes::upsert_shot(&root, ep, shot_id, patch)?);
                    }
                    let manifest = match last {
                        Some(m) => m,
                        None => episodes::read_manifest(&root, ep)?.1,
                    };
                    print_ok(manifest);
                } else {
                    let shot_id = value
                        .get("id")
                        .and_then(|v| v.as_str())
                        .map(str::to_owned)
                        .or_else(|| args.get("--shot").map(str::to_owned))
                        .ok_or_else(|| AppError::new("input", "缺少分镜 id"))?;
                    let patch: ShotPatch = serde_json::from_value(value)?;
                    print_ok(episodes::upsert_shot(&root, ep, &shot_id, patch)?);
                }
            } else {
                let shot_id = args.require("--shot")?;
                let patch = ShotPatch {
                    title: args.get("--title").map(str::to_owned),
                    status: args.get("--status").map(str::to_owned),
                    summary: args.get("--summary").map(str::to_owned),
                    scene_asset_id: args.get("--scene").map(str::to_owned),
                    custom_script: args.get("--script").map(str::to_owned),
                    review_status: args.get("--review-status").map(str::to_owned),
                    review_note: args.get("--review-note").map(str::to_owned),
                    ..Default::default()
                };
                print_ok(episodes::upsert_shot(&root, ep, shot_id, patch)?);
            }
        }
        ("shot", "history") => {
            let root = resolve_project(&args)?;
            let ep = args.require("--episode")?;
            let shot = args.require("--shot")?;
            let (dir_name, _) = episodes::resolve_episode_dir(&root, ep)?;
            let items =
                db::list_render_history(&root, &episodes::document_rel_path(&dir_name), shot)?;
            print_ok(items);
        }
        ("tts", "submit") => {
            let root = resolve_project(&args)?;
            let ep = args.require("--episode")?;
            let shot = args.require("--shot")?;
            let p = prefs::read_prefs_in(&data_dir)?;
            let recs = service::synthesize_shot(
                &root,
                &p,
                ep,
                shot,
                args.get("--line"),
                args.get("--route"),
                args.has("--force"),
            )
            .await?;
            print_ok(recs);
        }
        ("tts", "batch") => {
            let root = resolve_project(&args)?;
            let ep = args.require("--episode")?;
            let p = prefs::read_prefs_in(&data_dir)?;
            let recs = service::synthesize_episode(
                &root,
                &p,
                ep,
                args.get("--route"),
                args.has("--force"),
            )
            .await?;
            print_ok(recs);
        }
        ("tts", "import") => {
            let root = resolve_project(&args)?;
            let ep = args.require("--episode")?;
            let shot = args.require("--shot")?;
            let line = args.require("--line")?;
            let file = args.require("--file")?;
            let rec = tts::import_line_audio(&root, ep, shot, line, Path::new(file))?;
            print_ok(rec);
        }
        ("render", "submit") => {
            let root = resolve_project(&args)?;
            let ep = args.require("--episode")?;
            let shot = args.require("--shot")?;
            let backend = args.require("--backend")?;
            let p = prefs::read_prefs_in(&data_dir)?;
            let res = service::submit_render(
                &root,
                &p,
                Some(&data_dir),
                service::SubmitRenderRequest {
                    episode: ep.to_owned(),
                    shot_id: shot.to_owned(),
                    backend: backend.to_owned(),
                    tier: args.get("--tier").map(str::to_owned),
                    engine: args.get("--engine").map(str::to_owned),
                    width: args.get("--width").and_then(|v| v.parse().ok()),
                    height: args.get("--height").and_then(|v| v.parse().ok()),
                    samples: args.get("--samples").and_then(|v| v.parse().ok()),
                    output_mode: args.get("--output-mode").map(str::to_owned),
                    route: args.get("--route").map(str::to_owned),
                },
                None,
            )
            .await?;
            print_ok(res);
        }
        ("render", "poll") => {
            let root = resolve_project(&args)?;
            let task = args.require("--task")?;
            let p = prefs::read_prefs_in(&data_dir)?;
            print_ok(render_worker_client::poll_render(&root, &p, task).await?);
        }
        ("render", "import") => {
            let root = resolve_project(&args)?;
            let ep = args.require("--episode")?;
            let shot = args.require("--shot")?;
            let file = args.require("--file")?;
            let tier = args.get("--tier").unwrap_or("final");
            print_ok(service::import_rendered_video(
                &root,
                ep,
                shot,
                Path::new(file),
                tier,
            )?);
        }
        ("video", "mux") => {
            let root = resolve_project(&args)?;
            let ep = args.require("--episode")?;
            let shot = args.require("--shot")?;
            let file = service::mux_shot_dialogue(&root, ep, shot, args.get("--video"))?;
            print_ok(json!({ "file": file }));
        }
        ("video", "trim") => {
            let root = resolve_project(&args)?;
            let ep = args.require("--episode")?;
            let video = args.require("--video")?;
            let start: f64 = args
                .require("--start")?
                .parse()
                .map_err(|_| AppError::new("input", "start 须为数字"))?;
            let end: f64 = args
                .require("--end")?
                .parse()
                .map_err(|_| AppError::new("input", "end 须为数字"))?;
            let (dir_name, _) = episodes::resolve_episode_dir(&root, ep)?;
            let media = ffmpeg::trim_video(
                &root,
                &episodes::document_rel_path(&dir_name),
                video,
                start,
                end,
            )?;
            print_ok(media);
        }
        ("video", "merge") => {
            let root = resolve_project(&args)?;
            let ep = args.require("--episode")?;
            let videos: Option<Vec<String>> = args.get("--videos").map(|raw| {
                raw.split(',')
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect()
            });
            let note = args.get("--note").unwrap_or("");
            let res =
                service::merge_episode(&root, ep, videos.as_deref(), note, !args.has("--no-mux"))?;
            print_ok(res);
        }
        _ => {
            return Err(AppError::new(
                "input",
                format!("未知命令：{cmd} {sub}（运行 drama-craft-cli help 查看用法）"),
            ));
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let raw: Vec<String> = env::args().skip(1).collect();
    let parsed = match parse_args(raw) {
        Ok(v) => v,
        Err(e) => {
            print_err(&e);
            return ExitCode::from(2);
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            print_err(&AppError::new("runtime", e.to_string()));
            return ExitCode::from(1);
        }
    };
    match runtime.block_on(dispatch(parsed)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            print_err(&e);
            ExitCode::from(1)
        }
    }
}

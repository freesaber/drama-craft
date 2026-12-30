use drama_craft_lib::{
    episodes::{self, ShotPatch},
    ffmpeg, generation, prefs, service,
    storage::{self, AppError, Result},
    templates,
};
use serde_json::json;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

const HELP_TEXT: &str = r#"drama-craft-cli — DramaCraft v2 本地智能体中间层 CLI（输出 JSON）

全局选项：
  --project <path>      指定项目目录（默认从当前目录向上查找 .drama-craft/project.json）
  --data-dir <path>     指定应用数据目录（覆盖 DRAMACRAFT_DATA_DIR 与默认路径）

命令：
  help                                    显示本帮助
  project info                            查看项目元数据与生效策略
  project init --parent <dir> --name <n> [--voices <dir>] [--characters <dir>]
  models list                             列出已配置平台（不含密钥）、模型路由与生成策略
  models guide <wan|seedance|h3>          读取指定模型族的提示词参考卡片
  provider balance --provider <id|name>   查询小云雀账号积分余额
  episode list                            列出全部分集
  episode init <id> <title>               初始化分集独立目录与 manifest.json
  episode status <id>                     查看分集状态、分镜与任务计数
  shot upsert --episode <id> --shot <S> [字段选项] | --json-file <file>
  shot history --episode <id> --shot <S>  查看单镜 SQLite 生成历史
  video submit --episode <id> --shot <S> [--resolution <res>] [--tier draft|final|manual]
               [--route <id|name>] [--duration <sec>] [--mode reference|first_frame]
               [--seed <n>] [--prompt <text> | --prompt-file <file>]
               [--image <ref>]... [--audio <ref>]...
  video poll --task <task_id> [--auto-frames]
  video wait [--episode <id>] [--task <id>]... [--timeout 900] [--interval 5] [--auto-frames]
  video list [--episode <id>] [--status <status>] [--limit 100]
  video frames --episode <id> --video <ref> [--cols 3] [--rows 2] [--output <rel>]
  video trim --episode <id> --video <ref> --start <sec> --end <sec>
  video merge --episode <id> [--videos <ref1,ref2>] [--note <text>]
  audio submit --episode <id> --character <name> --voice <ref>
               (--text <t> | --text-file <file>) [--route <id|name>]
  audio poll --task <task_id>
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
        "--episode",
        "--shot",
        "--json-file",
        "--title",
        "--status",
        "--summary",
        "--prompt",
        "--prompt-file",
        "--duration",
        "--aspect-ratio",
        "--route",
        "--mode",
        "--first-frame",
        "--image",
        "--audio",
        "--select-video",
        "--select-draft",
        "--select-final",
        "--review-status",
        "--review-note",
        "--note",
        "--tier",
        "--resolution",
        "--seed",
        "--task",
        "--timeout",
        "--interval",
        "--limit",
        "--video",
        "--videos",
        "--cols",
        "--rows",
        "--output",
        "--start",
        "--end",
        "--character",
        "--voice",
        "--text",
        "--text-file",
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

    fn get_all(&self, key: &str) -> Vec<String> {
        self.flags
            .iter()
            .filter(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .collect()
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

fn read_prompt_arg(args: &ParsedArgs) -> Result<Option<String>> {
    if let Some(file) = args.get("--prompt-file") {
        let text = fs::read_to_string(file)
            .map_err(|e| AppError::new("io", format!("无法读取提示词文件 {file}：{e}")))?;
        return Ok(Some(text));
    }
    Ok(args.get("--prompt").map(str::to_owned))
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
            let p = prefs::read_prefs_in(&data_dir)?;
            let (config, _) = prefs::resolved_generation_config(&p);
            let policy = prefs::effective_policy(&config, meta.policy.as_ref(), None);
            print_ok(json!({
                "root": storage::regular_path(&root),
                "metadata": meta,
                "warning": warning,
                "effectivePolicy": policy,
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
            let project_override = resolve_project(&args)
                .ok()
                .and_then(|r| storage::load_project(&r).ok())
                .and_then(|(m, _)| m.policy);
            let catalog = prefs::model_catalog(&p, project_override.as_ref(), None);
            print_ok(catalog);
        }
        ("models", "guide") => {
            let family = args.pos(2, "模型族（wan / seedance / h3）")?;
            let content = templates::model_guide(Some(&data_dir), family)?;
            print_ok(json!({ "family": family, "content": content }));
        }
        ("provider", "balance") => {
            let provider = args.require("--provider")?;
            let p = prefs::read_prefs_in(&data_dir)?;
            let balance = service::check_balance(&p, provider).await?;
            print_ok(balance);
        }
        ("episode", "list") => {
            let root = resolve_project(&args)?;
            let items = episodes::list_episodes(&root)?;
            print_ok(items);
        }
        ("episode", "init") => {
            let root = resolve_project(&args)?;
            let id = args.pos(2, "分集编号")?;
            let title = args.pos(3, "分集标题")?;
            let detail = episodes::init_episode(&root, id, title)?;
            print_ok(detail);
        }
        ("episode", "status") => {
            let root = resolve_project(&args)?;
            let id = args.pos(2, "分集编号或目录名")?;
            let detail = episodes::load_episode(&root, id)?;
            let p = prefs::read_prefs_in(&data_dir)?;
            let policy = service::resolve_policy_for_episode(&root, &p, &detail.manifest)?;
            let records = generation::list_by_document(&root, &detail.document_path)?;
            let active: Vec<_> = records
                .iter()
                .filter(|r| !generation::is_terminal_status(&r.status))
                .cloned()
                .collect();
            print_ok(json!({
                "dirName": detail.dir_name,
                "documentPath": detail.document_path,
                "manifest": detail.manifest,
                "totalJobs": detail.total_jobs,
                "shotAttempts": detail.shot_attempts,
                "activeTasks": active,
                "effectivePolicy": policy,
            }));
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
                    let manifest = episodes::upsert_shot(&root, ep, &shot_id, patch)?;
                    print_ok(manifest);
                }
            } else {
                let shot_id = args.require("--shot")?;
                let images = args.get_all("--image");
                let audios = args.get_all("--audio");
                let duration = args
                    .get("--duration")
                    .map(|v| {
                        v.parse::<i16>()
                            .map_err(|_| AppError::new("input", "duration 须为整数"))
                    })
                    .transpose()?;
                let patch = ShotPatch {
                    title: args.get("--title").map(str::to_owned),
                    status: args.get("--status").map(str::to_owned),
                    summary: args.get("--summary").map(str::to_owned),
                    prompt: read_prompt_arg(&args)?,
                    duration,
                    aspect_ratio: args.get("--aspect-ratio").map(str::to_owned),
                    preferred_route: args.get("--route").map(str::to_owned),
                    task_mode: args.get("--mode").map(str::to_owned),
                    first_frame: args.get("--first-frame").map(str::to_owned),
                    first_frame_prompt: None,
                    first_frame_image_refs: None,
                    image_refs: (!images.is_empty()).then_some(images),
                    audio_refs: (!audios.is_empty()).then_some(audios),
                    selected_draft: args.get("--select-draft").map(str::to_owned),
                    selected_final: args.get("--select-final").map(str::to_owned),
                    selected_video: args.get("--select-video").map(str::to_owned),
                    review_status: args.get("--review-status").map(str::to_owned),
                    review_note: args.get("--review-note").map(str::to_owned),
                    contact_sheet: None,
                };
                let manifest = episodes::upsert_shot(&root, ep, shot_id, patch)?;
                print_ok(manifest);
            }
        }
        ("shot", "history") => {
            let root = resolve_project(&args)?;
            let ep = args.require("--episode")?;
            let shot = args.require("--shot")?;
            let (dir_name, _) = episodes::resolve_episode_dir(&root, ep)?;
            let items = generation::history(&root, &episodes::document_rel_path(&dir_name), shot)?;
            print_ok(items);
        }
        ("video", "submit") => {
            let root = resolve_project(&args)?;
            let ep = args.require("--episode")?;
            let shot = args.require("--shot")?;
            let tier = args.get("--tier").unwrap_or("draft");
            if !matches!(tier, "draft" | "final" | "manual") {
                return Err(AppError::new(
                    "input",
                    "CLI 参数 --tier 仅支持 draft、final 或 manual",
                ));
            }
            let duration = args
                .get("--duration")
                .map(|v| {
                    v.parse::<i16>()
                        .map_err(|_| AppError::new("input", "duration 须为整数"))
                })
                .transpose()?;
            let seed = args
                .get("--seed")
                .map(|v| {
                    v.parse::<i64>()
                        .map_err(|_| AppError::new("input", "seed 须为整数"))
                })
                .transpose()?;
            let images = args.get_all("--image");
            let audios = args.get_all("--audio");
            let p = prefs::read_prefs_in(&data_dir)?;
            let res = service::submit_video(
                &root,
                &p,
                service::SubmitVideoRequest {
                    episode: ep.to_owned(),
                    shot_id: shot.to_owned(),
                    route: args.get("--route").map(str::to_owned),
                    tier: tier.to_owned(),
                    resolution: args.get("--resolution").map(str::to_owned),
                    duration,
                    prompt: read_prompt_arg(&args)?,
                    seed,
                    task_mode: args.get("--mode").map(str::to_owned),
                    image_refs: (!images.is_empty()).then_some(images),
                    audio_refs: (!audios.is_empty()).then_some(audios),
                    enforce_guardrails: false,
                },
            )
            .await?;
            print_ok(res);
        }
        ("video", "poll") => {
            let root = resolve_project(&args)?;
            let task = args.require("--task")?;
            let auto_frames = args.has("--auto-frames");
            let p = prefs::read_prefs_in(&data_dir)?;
            let (record, sheet) = service::poll_task(&root, &p, task, auto_frames).await?;
            print_ok(json!({ "record": record, "contactSheet": sheet }));
        }
        ("video", "wait") => {
            let root = resolve_project(&args)?;
            let tasks = args.get_all("--task");
            let ep = args.get("--episode");
            let timeout = args
                .get("--timeout")
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(900);
            let interval = args
                .get("--interval")
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(5);
            let auto_frames = args.has("--auto-frames");
            let p = prefs::read_prefs_in(&data_dir)?;
            let res =
                service::wait_tasks(&root, &p, ep, &tasks, timeout, interval, auto_frames).await?;
            print_ok(res);
        }
        ("video", "list") => {
            let root = resolve_project(&args)?;
            let limit = args
                .get("--limit")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(100);
            let mut records = if let Some(ep) = args.get("--episode") {
                let (dir_name, _) = episodes::resolve_episode_dir(&root, ep)?;
                generation::list_by_document(&root, &episodes::document_rel_path(&dir_name))?
            } else {
                generation::list_all(&root, limit)?
            };
            if let Some(status) = args.get("--status") {
                records.retain(|r| r.status.eq_ignore_ascii_case(status));
            }
            records.truncate(limit);
            print_ok(records);
        }
        ("video", "frames") => {
            let root = resolve_project(&args)?;
            let ep = args.require("--episode")?;
            let video = args.require("--video")?;
            let cols = args
                .get("--cols")
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(3);
            let rows = args
                .get("--rows")
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(2);
            let output = args.get("--output");
            let (dir_name, _) = episodes::resolve_episode_dir(&root, ep)?;
            let sheet = ffmpeg::extract_contact_sheet(
                &root,
                &episodes::document_rel_path(&dir_name),
                video,
                cols,
                rows,
                output,
            )?;
            print_ok(json!({ "episodeDir": dir_name, "contactSheet": sheet }));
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
            let res = service::merge_episode(&root, ep, videos.as_deref(), note)?;
            print_ok(res);
        }
        ("audio", "submit") => {
            let root = resolve_project(&args)?;
            let ep = args.require("--episode")?;
            let character = args.require("--character")?;
            let voice = args.require("--voice")?;
            let text = if let Some(file) = args.get("--text-file") {
                fs::read_to_string(file)
                    .map_err(|e| AppError::new("io", format!("无法读取台词文件 {file}：{e}")))?
            } else {
                args.require("--text")?.to_owned()
            };
            let route = args.get("--route");
            let p = prefs::read_prefs_in(&data_dir)?;
            let record =
                service::submit_audio(&root, &p, ep, character, &text, voice, route).await?;
            print_ok(record);
        }
        ("audio", "poll") => {
            let root = resolve_project(&args)?;
            let task = args.require("--task")?;
            let p = prefs::read_prefs_in(&data_dir)?;
            let record = service::poll_audio(&root, &p, task).await?;
            print_ok(record);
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

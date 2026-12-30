use drama_craft_lib::{episodes, prefs, settings, storage};
use std::{collections::HashMap, fs, process::Command};
use tempfile::tempdir;

#[test]
fn creates_v2_project_without_locked_model_and_enforces_hash_save() {
    let dir = tempdir().unwrap();
    let root = storage::create_project(dir.path(), "殿前纪事", None, None, None).unwrap();

    let (meta, warning) = storage::load_project(&root).unwrap();
    assert_eq!(meta.format_version, 2);
    assert_eq!(meta.layout, "episodes-v2");
    assert!(warning.is_none());
    assert!(root.join("原始剧本").is_dir());
    assert!(root.join("episodes").is_dir());
    assert!(root.join("公共素材/角色").is_dir());
    assert!(root.join("公共素材/场景").is_dir());
    assert!(root.join("公共素材/机位图").is_dir());
    assert!(root.join("公共素材/道具").is_dir());
    assert!(root.join("AGENTS.md").is_file());
    assert!(root.join("assets.json").is_file());

    let agents = fs::read_to_string(root.join("AGENTS.md")).unwrap();
    assert!(agents.contains("drama-craft-cli"));
    assert!(agents.contains("Gate 1"));
    assert!(agents.contains("Gate 2"));

    // Hash precondition prevents silent overwrite
    let snap = storage::read_document(&root, "剧本大纲.md").unwrap();
    let saved = storage::save_document(&root, "剧本大纲.md", "# 更新大纲\n", &snap.hash).unwrap();
    assert_ne!(saved.hash, snap.hash);
    let conflict = storage::save_document(&root, "剧本大纲.md", "# 过期写入\n", &snap.hash);
    assert_eq!(conflict.unwrap_err().code, "conflict");

    // Path traversal blocked
    assert!(storage::read_document(&root, "../secret.md").is_err());
    assert!(storage::read_document(&root, ".drama-craft/project.json").is_err());
}

#[test]
fn cli_hides_api_keys_and_enforces_approval_gates() {
    let workspace = tempdir().unwrap();
    let data_dir = tempdir().unwrap();

    let provider_id = "11111111-1111-4111-8111-111111111111".to_string();
    let route_id = "22222222-2222-4222-8222-222222222222".to_string();
    let p = prefs::Preferences {
        generation_configuration: settings::Configuration {
            schema_version: 2,
            providers: vec![settings::PlatformAccount {
                id: provider_id.clone(),
                name: "小云雀主号".into(),
                platform: "xiaoyunque".into(),
                base_url: "https://xyq.jianying.com".into(),
                ..Default::default()
            }],
            profiles: vec![settings::ApiProfile {
                id: route_id.clone(),
                name: "Seedance 2.6 主力".into(),
                platform_type: "xiaoyunque".into(),
                provider_id: provider_id.clone(),
                model: "Seedance_2.6".into(),
                submit_url: "https://xyq.jianying.com/api/biz/v1/skill/submit_run".into(),
                query_url: "https://xyq.jianying.com/api/biz/v1/agent/query_generate_video_result"
                    .into(),
                upload_url: "https://xyq.jianying.com/api/biz/v1/skill/upload_file".into(),
                resolutions: r#"["480p横(16:9)","720p横(16:9)","1080p横(16:9)"]"#.into(),
                notes: "主力长镜".into(),
                ..Default::default()
            }],
            active_profile_id: route_id.clone(),
            ..Default::default()
        },
        provider_authorizations: HashMap::from([(provider_id, "SUPER-SECRET-TOKEN-999".into())]),
        ..Default::default()
    };
    prefs::write_prefs_in(data_dir.path(), &p).unwrap();

    let root = storage::create_project(
        workspace.path(),
        "测试短剧",
        None,
        None,
        Some(data_dir.path()),
    )
    .unwrap();
    let cli = env!("CARGO_BIN_EXE_drama-craft-cli");

    // 1. models list must never leak secret token
    let out = Command::new(cli)
        .args([
            "--data-dir",
            data_dir.path().to_str().unwrap(),
            "--project",
            root.to_str().unwrap(),
            "models",
            "list",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(!stdout.contains("SUPER-SECRET-TOKEN-999"));
    assert!(stdout.contains("Seedance_2.6"));
    assert!(stdout.contains("primary"));

    // 2. episode init
    let init = Command::new(cli)
        .args([
            "--data-dir",
            data_dir.path().to_str().unwrap(),
            "--project",
            root.to_str().unwrap(),
            "episode",
            "init",
            "0001",
            "殿前归信",
        ])
        .output()
        .unwrap();
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );

    // 3. video submit before Gate 1 approval must fail with approval_required
    let submit = Command::new(cli)
        .args([
            "--data-dir",
            data_dir.path().to_str().unwrap(),
            "--project",
            root.to_str().unwrap(),
            "video",
            "submit",
            "--episode",
            "0001",
            "--shot",
            "S0001",
            "--prompt",
            "秦墨步入王宫大殿",
            "--tier",
            "draft",
        ])
        .output()
        .unwrap();
    assert!(!submit.status.success());
    let stderr = String::from_utf8(submit.stderr).unwrap();
    assert!(stderr.contains("approval_required"), "{stderr}");

    // Approve Gate 1 and verify manual invalid tier rejected on CLI
    episodes::set_approval(&root, "0001", "script", true, None).unwrap();
    let bad_tier = Command::new(cli)
        .args([
            "--data-dir",
            data_dir.path().to_str().unwrap(),
            "--project",
            root.to_str().unwrap(),
            "video",
            "submit",
            "--episode",
            "0001",
            "--shot",
            "S0001",
            "--tier",
            "manual",
        ])
        .output()
        .unwrap();
    assert!(!bad_tier.status.success());
}

#[test]
fn audio_routes_share_platform_account_and_migrate_legacy_audio_tokens() {
    let autodl_id = "11111111-1111-4111-8111-111111111111".to_string();
    let video_id = "22222222-2222-4222-8222-222222222222".to_string();
    let legacy_audio_id = "33333333-3333-4333-8333-333333333333".to_string();
    let qw_id = "44444444-4444-4444-8444-444444444444".to_string();
    let qw_audio_id = "55555555-5555-4555-8555-555555555555".to_string();

    let mut p = prefs::Preferences {
        generation_configuration: settings::Configuration {
            schema_version: 2,
            providers: vec![
                settings::PlatformAccount {
                    id: autodl_id.clone(),
                    name: "AutoDL 主号".into(),
                    platform: "autodl".into(),
                    base_url: "https://autodl.art".into(),
                    ..Default::default()
                },
                settings::PlatformAccount {
                    id: qw_id.clone(),
                    name: "千问按量".into(),
                    platform: "qianwen".into(),
                    base_url: "https://maas.qianwenaiapi.com/api/v1".into(),
                    ..Default::default()
                },
            ],
            profiles: vec![
                settings::ApiProfile {
                    id: video_id.clone(),
                    name: "H3 极速".into(),
                    platform_type: "autodl".into(),
                    provider_id: autodl_id.clone(),
                    submit_url:
                        "https://autodl.art/api/v1/comfyui/comfyui_workflow/minimax_h3_adl_int8"
                            .into(),
                    query_url:
                        "https://autodl.art/api/v1/comfyui/comfyui_workflow/result/{task_id}".into(),
                    resolutions: r#"["768p横"]"#.into(),
                    ..Default::default()
                },
                settings::ApiProfile {
                    id: qw_audio_id.clone(),
                    name: "千问 TTS".into(),
                    platform_type: "qianwen".into(),
                    modality: "audio".into(),
                    provider_id: qw_id.clone(),
                    model: "qwen-audio-3.1-tts-flash".into(),
                    ..Default::default()
                },
            ],
            active_profile_id: video_id.clone(),
            ..Default::default()
        },
        provider_authorizations: HashMap::from([
            (autodl_id.clone(), "Token autodl-shared".into()),
            (qw_id, "sk-ws-qw".into()),
        ]),
        ..Default::default()
    };
    p.audio_configuration.active_profile_id = legacy_audio_id.clone();
    p.audio_configuration
        .profiles
        .push(drama_craft_lib::audio::ApiProfile {
            id: legacy_audio_id.clone(),
            name: "IndexTTS2".into(),
            platform_type: "autodl".into(),
            submit_url: "https://autodl.art/api/v1/comfyui/comfyui_workflow/indextts2-v1".into(),
            query_url: "https://autodl.art/api/v1/comfyui/comfyui_workflow/result/{task_id}".into(),
            has_authorization: false,
        });
    p.audio_authorizations
        .insert(legacy_audio_id.clone(), "Token autodl-shared".into());

    let (cfg, tokens) = prefs::resolved_generation_config(&p);
    // Deduplicated into the same AutoDL provider because base_url + token match.
    assert_eq!(cfg.providers.len(), 2);
    assert_eq!(cfg.profiles.len(), 3);
    assert_eq!(cfg.policy.default_audio_route_id, legacy_audio_id);
    assert_eq!(
        tokens.get(&autodl_id).map(String::as_str),
        Some("Token autodl-shared")
    );

    let (audio_settings, _) = prefs::resolve_audio_settings(&p, None, None).unwrap();
    assert_eq!(audio_settings.authorization, "Token autodl-shared");

    // Qianwen audio route shares the key, normalizes cleanly, and resolves directly for TTS synthesis.
    let normalized = cfg.normalize().unwrap();
    let qw_profile = normalized
        .profiles
        .iter()
        .find(|item| item.id == qw_audio_id)
        .unwrap();
    assert_eq!(
        qw_profile.submit_url,
        "https://maas.qianwenaiapi.com/api/v1/services/aigc/multimodal-generation/generation"
    );
    let (qw_audio_settings, _) =
        prefs::resolve_audio_settings(&p, Some(&qw_audio_id), None).unwrap();
    assert_eq!(qw_audio_settings.platform_type, "qianwen");
    assert_eq!(qw_audio_settings.model, "qwen-audio-3.1-tts-flash");
    assert_eq!(qw_audio_settings.authorization, "sk-ws-qw");
    assert_eq!(
        qw_audio_settings.submit_url,
        "https://maas.qianwenaiapi.com/api/v1/services/aigc/multimodal-generation/generation"
    );

    // Video lookup rejects selecting an audio route.
    assert!(prefs::resolve_generation_settings(&p, Some(&legacy_audio_id), None).is_err());
}

use drama_craft_lib::{assets, episodes, prefs, settings, storage};
use std::{collections::HashMap, fs, process::Command};
use tempfile::tempdir;

#[test]
fn creates_v3_blender_tts_project_and_enforces_hash_save() {
    let dir = tempdir().unwrap();
    let root = storage::create_project(dir.path(), "殿前纪事", None, None, None).unwrap();

    let (meta, warning) = storage::load_project(&root).unwrap();
    assert_eq!(meta.format_version, 3);
    assert_eq!(meta.layout, "blender-tts-v3");
    assert!(warning.is_none());
    assert!(root.join("原始剧本").is_dir());
    assert!(root.join("episodes").is_dir());
    for sub in ["角色", "场景", "道具", "动作", "贴图", "音色"] {
        assert!(root.join("公共素材").join(sub).is_dir());
    }
    assert!(root.join("AGENTS.md").is_file());
    assert!(root.join("assets.json").is_file());

    let agents = fs::read_to_string(root.join("AGENTS.md")).unwrap();
    assert!(agents.contains("drama-craft-cli"));
    assert!(agents.contains("Blender 3.6"));
    assert!(!agents.contains("Gate 1"));
    assert!(!agents.contains("Gate 2"));

    let cat = assets::read_assets(&root).unwrap();
    assert_eq!(cat.schema_version, 3);

    // Hash precondition prevents silent overwrite
    let snap = storage::read_document(&root, "剧本大纲.md").unwrap();
    let saved = storage::save_document(&root, "剧本大纲.md", "# 更新大纲\n", &snap.hash).unwrap();
    assert_ne!(saved.hash, snap.hash);
    let conflict = storage::save_document(&root, "剧本大纲.md", "# 过期写入\n", &snap.hash);
    assert_eq!(conflict.unwrap_err().code, "conflict");

    // Path traversal & symlink-hidden files blocked
    assert!(storage::read_document(&root, "../secret.md").is_err());
    assert!(storage::read_document(&root, ".drama-craft/project.json").is_err());
    assert!(storage::safe_shared_asset_path(&root, "公共素材/../secret.blend", false).is_err());
    assert!(storage::safe_shared_asset_path(&root, "episodes/0001/a.png", false).is_err());
}

#[test]
fn cli_hides_api_keys_manages_assets_and_exports_render_bundle() {
    let workspace = tempdir().unwrap();
    let data_dir = tempdir().unwrap();

    let prov_id = "11111111-1111-4111-8111-111111111111".to_string();
    let tts_id = "22222222-2222-4222-8222-222222222222".to_string();
    let render_id = "33333333-3333-4333-8333-333333333333".to_string();
    let p = prefs::Preferences {
        api_configuration: settings::Configuration {
            schema_version: 3,
            providers: vec![settings::PlatformAccount {
                id: prov_id.clone(),
                name: "自建 GPU 节点".into(),
                platform: "custom".into(),
                base_url: "https://gpu.example.test".into(),
                ..Default::default()
            }],
            profiles: vec![
                settings::ApiProfile {
                    id: tts_id.clone(),
                    name: "通用 TTS".into(),
                    platform_type: "custom".into(),
                    modality: "tts".into(),
                    provider_id: prov_id.clone(),
                    model: "demo-tts".into(),
                    submit_url: "https://gpu.example.test/tts".into(),
                    ..Default::default()
                },
                settings::ApiProfile {
                    id: render_id.clone(),
                    name: "Blender 3.6 Worker".into(),
                    platform_type: "custom".into(),
                    modality: "render".into(),
                    provider_id: prov_id.clone(),
                    submit_url: "https://gpu.example.test/submit".into(),
                    query_url: "https://gpu.example.test/result/{task_id}".into(),
                    ..Default::default()
                },
            ],
            default_tts_route_id: tts_id,
            default_render_route_id: render_id,
        },
        provider_authorizations: HashMap::from([(prov_id, "SUPER-SECRET-TOKEN-999".into())]),
        ..Default::default()
    };
    prefs::write_prefs_in(data_dir.path(), &p).unwrap();

    let root = storage::create_project(
        workspace.path(),
        "测试3D剧",
        None,
        None,
        Some(data_dir.path()),
    )
    .unwrap();
    fs::write(
        root.join("公共素材/场景/王宫大殿.blend"),
        b"synthetic-blend",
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
    assert!(stdout.contains("Blender 3.6 Worker"));
    assert!(stdout.contains("ready"));

    // 2. register asset & init episode & shot
    let asset_json = workspace.path().join("asset.json");
    fs::write(
        &asset_json,
        r#"{
          "id": "SCENE_PALACE",
          "type": "scene",
          "name": "王宫大殿",
          "file": "公共素材/场景/王宫大殿.blend"
        }"#,
    )
    .unwrap();
    let out_asset = Command::new(cli)
        .args([
            "--data-dir",
            data_dir.path().to_str().unwrap(),
            "--project",
            root.to_str().unwrap(),
            "asset",
            "upsert",
            "--json-file",
            asset_json.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out_asset.status.success(),
        "{}",
        String::from_utf8_lossy(&out_asset.stderr)
    );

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

    let upsert = Command::new(cli)
        .args([
            "--data-dir",
            data_dir.path().to_str().unwrap(),
            "--project",
            root.to_str().unwrap(),
            "shot",
            "upsert",
            "--episode",
            "0001",
            "--shot",
            "S0001",
            "--title",
            "廊下接信",
            "--scene",
            "SCENE_PALACE",
        ])
        .output()
        .unwrap();
    assert!(
        upsert.status.success(),
        "{}",
        String::from_utf8_lossy(&upsert.stderr)
    );

    // 3. No approval gates block bundle_export
    let bundle = Command::new(cli)
        .args([
            "--data-dir",
            data_dir.path().to_str().unwrap(),
            "--project",
            root.to_str().unwrap(),
            "render",
            "submit",
            "--episode",
            "0001",
            "--shot",
            "S0001",
            "--backend",
            "bundle_export",
            "--engine",
            "cycles",
        ])
        .output()
        .unwrap();
    assert!(
        bundle.status.success(),
        "{}",
        String::from_utf8_lossy(&bundle.stderr)
    );
    let b_out = String::from_utf8(bundle.stdout).unwrap();
    assert!(b_out.contains("exported"));
    assert!(b_out.contains("render_bundle") || b_out.contains("bundles"));

    let detail = episodes::load_episode(&root, "0001").unwrap();
    assert_eq!(detail.total_render_jobs, 1);
    assert_eq!(detail.manifest.shots[0].status, "bundled");
}

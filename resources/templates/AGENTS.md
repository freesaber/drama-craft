# {{PROJECT_NAME}} · 3D 制作与 TTS 配音规范（DramaCraft v3）

> 本项目采用 **Blender 3.6 LTS（本地资产编辑/装配/可选白模预览）+ 可插拔云端渲染（渲染包或 HTTP Worker）+ TTS 逐句配音驱动时长与口型** 工作流。
> 所有平台密钥仅保存在 DramaCraft 本机应用数据目录，**严禁**写入项目文件、Markdown、JSON、SQLite 或日志。

## 一、项目目录结构

```text
{{PROJECT_NAME}}/
├── .drama-craft/
│   ├── project.json          # 项目元数据（不含绝对路径）
│   └── generations.sqlite3   # SQLite 账本（render_jobs + tts_jobs）
├── AGENTS.md                 # 本规范
├── assets.json               # 3D 资产与角色音色索引（schemaVersion: 3）
├── 剧本大纲.md
├── 全剧人物与对白.md
├── 公共素材/
│   ├── 角色/                 # .blend / .glb / .fbx + 可选 .thumb.png
│   ├── 场景/                 # 场景母版 .blend + 可选 .thumb.png
│   ├── 道具/                 # .blend / .glb / .fbx + 可选 .thumb.png
│   ├── 动作/                 # 动作/表情预设 .blend / .bvh
│   ├── 贴图/                 # 共享贴图 / HDRI（建议 .blend 内使用相对路径 //）
│   └── 音色/                 # 角色参考干声（.wav / .mp3）
└── episodes/
    └── 0001-殿前归信/
        ├── 剧本.md           # 人类可读分集剧本与导演笔记
        ├── manifest.json     # 分镜状态真相源（schemaVersion: 3，含 stage 集级设定与 shots 分镜段）
        ├── 舞台/             # 一集一份 Three.js 舞台工程（index.html + stage.js + shots.js）
        ├── 配音/             # TTS 干声 + 口型包络 *_lipsync.json
        ├── 音轨/             # BGM / 音效
        ├── 字幕/             # .srt / .ass
        ├── 脚本/             # 可选 Blender build_shot.py / 单镜参数
        ├── 制作/             # 录出或渲染的各段 MP4、渲染包 bundles/、logs/
        └── 成片_v01.mp4      # FFmpeg 合成成片
```

### 可选本地素材库参考
- 声音目录：`{{VOICE_DIRECTORY}}`
- 角色目录：`{{CHARACTER_DIRECTORY}}`

{{VOICE_CATALOG_SECTION}}

---

## 二、标准制作流程（无硬审批门）

1. **查看当前可用配置**：先运行 `drama-craft-cli models list`（不含密钥），根据用户已配置的 `tts` 与 `render` 路由及 `adapterStatus`（`ready` / `pending_adapter`）自行判断可用接口，并查看本机 Blender 检测状态。
2. **维护 3D 资产库**：使用 `drama-craft-cli asset upsert` 将复用的角色（如 `CHAR_QINMO`）、场景（如 `SCENE_PALACE`）、道具（如 `PROP_LETTER`）与动作（`.blend`/`.bvh`）登记到 `assets.json`，所有路径必须是项目内相对路径。
3. **编写分集剧本与 `manifest.json`**：运行 `drama-craft-cli episode init 0001 殿前归信`，再通过 `drama-craft-cli shot upsert` 逐镜绑定场景、角色/道具、机位、台词行（`lines`）。
4. **由智能体通过 CLI 自动配音与时长反推**：桌面端审片台仅展示完整对白与已生成的音频试听，不在界面手动逐句点配音。先通过 `drama-craft-cli models list` 查看用户配置的 TTS 路由（支持千问 `qwen-audio-3.1-tts-plus` 官方音色 ID `voice.voiceId` / `voiceOverride`，或 AutoDL IndexTTS2 参考音频 `voice.refPath`），建议按「同一角色连续说完的一段话」为一条对白，再运行 `drama-craft-cli tts batch --episode 0001`（或单镜 `tts submit`）。客户端会自动测量真实音频时长、反推 `startOffsetSec` 与 `frameEnd`，生成 RMS 口型驱动 `*_lipsync.json`，并按文本/音色哈希缓存避免重复扣费。
5. **装配与渲染（本地 3.6 + 云端 GPU）**：
   - 本地无独显或老显卡（如 Intel HD 4600）请优先使用 **Blender 3.6 LTS**：做 `assemble`（打包自包含 `.blend`）或极轻量 `local_workbench` 白模预览。
   - 成品渲染优先走 **云端 GPU**（如用户手动开机的 AutoDL / RunPod / 自建节点）：
     - 未部署 Worker 服务时：执行 `drama-craft-cli render submit --episode 0001 --shot S0001 --backend bundle_export` 导出渲染包 `.zip`，上传实例跑 `bash render.sh`，再导入回工作台；
     - 已部署 `blender_render_worker.py` 并配置 `render` 路由时：使用 `--backend http_worker` 自动提交与轮询下载。
   - 注意版本兼容：本地 **3.6 LTS** 保存的 `.blend` 可在云端 3.6/4.x 打开；请勿用 4.x 另存后覆盖回本地 3.6 工程。
6. **混音与一键合成成片**：运行 `drama-craft-cli video merge --episode 0001 --note "初版成片"`，自动将各镜 TTS 干声按偏移混入对应视频并拼接成 `成片_v0X.mp4`。

---

## 三、`drama-craft-cli` 常用命令速查

所有命令输出 JSON（成功：`{"ok":true,"data":...}`）。

```bash
# 查看已配置平台（不含密钥）、TTS / 渲染路由与 Blender 状态
drama-craft-cli models list
drama-craft-cli blender detect
drama-craft-cli blender open "公共素材/场景/王宫大殿.blend"

# 3D 资产索引
drama-craft-cli asset list
drama-craft-cli asset upsert --json-file asset.json

# 分集与分镜
drama-craft-cli episode list
drama-craft-cli episode init 0001 殿前归信
drama-craft-cli episode status 0001
drama-craft-cli shot upsert --episode 0001 --json-file shots.json
drama-craft-cli shot history --episode 0001 --shot S0001

# TTS 配音（自动测真实时长 + 反推帧数 + 口型 JSON）
drama-craft-cli tts submit --episode 0001 --shot S0001
drama-craft-cli tts batch --episode 0001

# Blender 装配 / 预览 / 导出渲染包 / 远端 Worker 提交
drama-craft-cli render submit --episode 0001 --shot S0001 --backend assemble
drama-craft-cli render submit --episode 0001 --shot S0001 --backend local_workbench
drama-craft-cli render submit --episode 0001 --shot S0001 --backend bundle_export --engine cycles
drama-craft-cli render submit --episode 0001 --shot S0001 --backend http_worker --route "<路由名或ID>"
drama-craft-cli render poll --task "<task_id>"

# 混音 / 裁切 / 按集合并成片
drama-craft-cli video mux --episode 0001 --shot S0001
drama-craft-cli video trim --episode 0001 --video "制作/S0001_final.mp4" --start 0.2 --end 4.5
drama-craft-cli video merge --episode 0001 --note "首版成片"
```

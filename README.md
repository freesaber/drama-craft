# DramaCraft · 剧匠

面向 AI 短剧制作的本地工作台与 CLI 工具链（Windows / Tauri 2）。

剧匠采用 **Agent 主导创作、客户端负责资源管理与密钥维护** 的分工模式：

- **Antigravity（反重力）、Codex 等本地智能体**负责核心生产工作——直接打开项目目录，阅读根目录 `AGENTS.md`，在对话中与用户确认剧本、分镜、模型与分辨率（如 480p / 720p / 1080p），完成生图并通过随仓编译的 `drama-craft-cli` 直接调用音视频模型与 FFmpeg。
- **剧匠桌面客户端**作为本地资源管理器、账号/模型维护工具与审片台——统一管理平台 Token 与模型路由，实时浏览分集素材、生成视频与任务记录，并保留单镜手动生成、切换版本、裁切与合并成片的图形化兜底入口。

全程本地运行，无需部署后端，也无需配置 MCP。

## 职责分工

| 角色 | 负责内容 |
| --- | --- |
| **本地 Agent**（Antigravity、Codex 等） | 在对话中协作完成剧本与分镜确认、生成角色/场景/首帧图片、维护 `manifest.json` 与 `assets.json`、通过 `drama-craft-cli` 直接按指定模型和分辨率提交音视频任务、抽帧自检与合并成片 |
| **DramaCraft 客户端** | 维护平台账号 Token 与默认视频/音频模型路由、管理项目与公共素材库、查看分集分镜与任务记录、审片批注、单镜手动生成/裁切/合并兜底 |
| **`drama-craft-cli`** | 供智能体调用的本地命令行（标准 JSON 输出），复用桌面端的本机账号密钥与项目 SQLite 账本，**明文密钥永不暴露给智能体** |

## 使用流程

### 1. 在客户端配置平台账号与模型

打开剧匠客户端，在顶栏进入 **「平台与模型设置」**（跨项目全局共享，密钥仅保存在本机应用数据目录的 `preferences.json`，不写入项目文件或日志）：

1. **平台账号**：按平台登记一次 API 密钥，同平台下的视频与音频路由共用密钥。
   - **小云雀**：使用 Access Key，支持查询积分余额。
   - **千问 AI 平台**：按量付费（`sk-ws-...`）与 Token Plan（`sk-sp-...`）需选择对应计费域。
   - **AutoDL**：使用 ComfyUI 令牌（[工作流列表](https://autodl.art/large-model/comfyui) · [令牌管理](https://autodl.art/large-model/tokens)）。
2. **模型路由**：自由填写远端模型名并区分视频/音频模态，可在列表中直接设为默认视频模型或默认配音模型：
   - **视频路由**：支持 AutoDL（如 `minimax_h3_*`）、千问（如 `happywan`、`wan3.0-video`）、小云雀（如 `MiniMax-H3`、`wan3.0`、`Seedance_2.5` / `Seedance_2.6` 等），可按需标记提示词参考族（`h3` / `wan` / `seedance`）。
   - **音频路由**：当前已实现 **AutoDL**（如 `indextts2-v1`）与 **千问 AI 平台**（如 `qwen-audio-3.1-tts-flash`，支持系统音色或本地角色音色复刻）；小云雀音频路由可先登记保存，暂不支持直接生成。
3. **命令行工具路径**：设置页底部可直接复制 `drama-craft-cli` 路径并查看本机数据目录。

> **验证状态说明**：视频平台适配器与音频适配器目前主要通过本地模拟 HTTP 服务完成自动化测试，真实账号的远程提交、下载与音色效果请以实际联调为准。详见 [模型接入与生成任务设计](doc/06-模型接入与生成任务设计.md)。

### 2. 创建项目

在首页点击 **「创建项目」**，选择父目录并填写项目名称（不再锁定单一视频模型）。项目会自动初始化目录结构与 `AGENTS.md`，同时支持指定已有角色目录或使用内置音色样本目录。

### 3. 用 Antigravity / Codex 打开项目开始制作

在 **Antigravity、Codex** 等本地智能体中直接打开刚创建的项目文件夹，发送指令让它先阅读 `AGENTS.md` 并按流程推进：

**从零创作示例：**

```text
请先阅读项目根目录的 AGENTS.md，按其中的流程与我完成短剧创作。
先讨论题材、风格、集数、单集时长、画幅及是否使用旁白。
确认后写入《剧本大纲.md》和《全剧人物与对白.md》，再逐集进入拆镜与制作。
```

**整理已有剧本示例（将原始设定/剧本放入 `原始剧本/` 后）：**

```text
请阅读项目根目录的 AGENTS.md 以及「原始剧本」目录中的全部材料。
按规范整理并输出定稿《剧本大纲.md》和《全剧人物与对白.md》，
汇报优化变更摘要，待我确认后再开始第 0001 集拆镜。
```

后续的分镜确认、画质选择（例如直接说“这镜用 720p 生成”或“全部升 1080p”）和重跑节奏都在智能体对话中直接控制，智能体会按需调用 `drama-craft-cli` 完成：
1. **全剧定稿**：输出 `剧本大纲.md` 与 `全剧人物与对白.md`。
2. **单集拆镜**：通过 `drama-craft-cli models list` 查看可用模型，初始化分集目录，写入 `剧本.md` 与 `manifest.json`。
3. **素材与首帧生图**：按「基础角色/道具 → 造型变体 → 空间机位图 → 场景图 → 分镜首帧」顺序生成并归档。
4. **视频与配音生成**：通过 `drama-craft-cli video submit`（可直接指定 `--resolution`、`--route` 等参数）和 `audio submit` 提交任务，下载结果并抽帧自检。
5. **剪辑与合并交付**：按需裁切并合并为分集成片。

### 4. 在客户端管理资源、审片与兜底操作

智能体读写磁盘或调用 CLI 后，客户端会自动刷新状态：

- **分集审片台**：查看分镜、首帧、历史生成视频与抽帧联系表，填写修改批注。
- **公共素材库**：集中浏览与核对 `公共素材/` 下的角色、场景、机位图、道具与音色资源。
- **任务记录**：查看项目 SQLite 账本（`.drama-craft/generations.sqlite3`）中的全部音视频生成记录与状态。
- **手动兜底**：需要人工介入时，可直接在客户端触发单镜手动生成、上传本地视频、切换历史版本、FFmpeg 裁切片头片尾或合并成片。

## 项目目录结构（v2）

```text
殿前纪事/
├── .drama-craft/
│   ├── project.json          # 项目元数据与可选策略覆盖
│   └── generations.sqlite3   # CLI 与桌面端共用的 SQLite 任务账本
├── AGENTS.md                 # 给智能体阅读的项目规范（由内置模板生成）
├── assets.json               # 全剧可复用资产索引（schemaVersion: 2）
├── 原始剧本/                 # 原始设定与分集草稿
├── 剧本大纲.md               # 定稿全剧大纲
├── 全剧人物与对白.md         # 定稿人物登记与逐集对白
├── 公共素材/                 # 跨集复用：角色/、场景/、机位图/、道具/、音色/、其他/
└── episodes/
    └── 0001-殿前归信/        # 每集独立目录
        ├── 剧本.md           # 面向人类审阅的干净 Markdown
        ├── manifest.json     # 机器状态真相源（分镜、选中版本、批注、成片）
        ├── 制作说明.md       # 可选：排戏笔记、语速核算与自检记录
        ├── 素材/             # 本集首帧与分步临时底图
        ├── 配音/             # 角色干声与音频切片
        ├── 音轨/             # 音效、BGM、混音
        ├── 字幕/             # srt / ass
        ├── 制作/             # 下载的候选视频与中间文件
        ├── 验收/             # 关键帧联系表与自检报告
        └── 成片_v01.mp4      # 本集合并输出成片
```

## `drama-craft-cli` 常用命令

所有命令均输出标准 JSON，默认从当前工作目录向上查找 `.drama-craft/project.json`：

- **项目与模型**：`project info` / `project init`、`models list`、`models guide <wan|seedance|h3>`、`provider balance`
- **分集与分镜**：`episode list` / `episode init <id> <title>` / `episode status <id>`、`shot upsert` / `shot history`
- **视频与剪辑**：`video submit` / `video poll` / `video wait [--auto-frames]` / `video list`、`video frames` / `video trim` / `video merge`
- **音频生成**：`audio submit` / `audio poll`

完整架构与协议细节见 [doc/11-v2智能体审片台架构.md](doc/11-v2智能体审片台架构.md)。

## 本地开发与构建

```powershell
npm ci
npm run ffmpeg:download   # 下载桌面端所需的 FFmpeg sidecar（不纳入 Git）
npm run tauri dev         # 启动桌面端开发环境
```

常用校验与打包命令：

```powershell
npm run check
npm test
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri build -- --no-bundle
```

## 许可

DramaCraft 自有源代码和配套文档采用 [MIT 许可证](LICENSE)。

内置音色样本随应用提供，供创作者参考角色音色；音色样本及其他第三方或私人素材各自适用其许可或使用条件。

桌面构建使用 FFmpeg essentials sidecar（GPL），以独立子进程调用。FFmpeg 二进制文件不纳入 Git。

# v3 架构：Blender 3.6 + 可插拔云端渲染 + TTS 工作台

## 一、定位变化

自 v3（`formatVersion: 3`, `layout: "blender-tts-v3"`）起，DramaCraft 从「2D 首帧 + 云端按秒 AI 视频生成」彻底转型为 **3D 资产管理 + 逐句 TTS 配音驱动时长/口型 + Blender 3.6 本地装配与可插拔云端渲染 + FFmpeg 成片合成** 工作台，不再兼容 v1/v2 AI 视频项目结构，也不再设置阻塞式审批门（Gate 1 / Gate 2）。

## 二、硬件分层（老核显 PC + 手动开机 GPU 实例）

针对本地无独显 / 老核显（如 Intel HD Graphics 4600，仅支持 OpenGL 4.3、无法运行 Blender 4.x+）的现实环境：

- **本地 PC（Blender 3.6 LTS + DramaCraft + FFmpeg sidecar）**
  - 资产管理与 `用 Blender 打开`（`.blend` / `.glb` / `.fbx` / `.bvh`）
  - 逐句 TTS 配音（含哈希缓存、`ffprobe` 真实时长测量、自动反推 `frameEnd`、RMS 口型 JSON）
  - 无头装配打包（`build_shot.py --mode assemble`）与可选极低开销 `Workbench` 白模预览
  - FFmpeg 混音 TTS 干声与一键合并成片（`成片_v0X.mp4`）
- **远端 GPU（不绑定特定平台，支持任意手动开机实例）**
  - **路径 A（零部署）**：导出自包含渲染包 `.zip`（含场景/角色/动作/音频/口型、`job.json`、`build_shot.py`、`render.sh`），上传到任意手动开机 Linux GPU 实例（如 AutoDL / RunPod / 自建 RTX 主机）执行 `bash render.sh`，完成后将 MP4 导入回工作台。
  - **路径 B（HTTP Worker）**：在实例内运行伴生脚本 [blender_render_worker.py](../resources/worker/blender_render_worker.py)，在客户端「设置 → 平台账号 / 路由」中新增 `render` 类型路由即可由桌面端或 `drama-craft-cli` 异步提交并轮询回传。

> 说明：本地以 **Blender 3.6 LTS** 保存的 `.blend` 可单向在云端 3.6 / 4.x 中打开；避免将云端 4.x 另存后的 `.blend` 覆盖回本地。

## 三、核心模块

- Rust 后端：`db.rs`（SQLite `render_jobs` / `tts_jobs`）、`assets.rs`（`assets.json` v3 与依赖检查）、`lipsync.rs`（RMS 包络口型驱动）、`tts.rs`（可扩展 TTS 调用与缓存）、`blender.rs`（3.6 探测/打开/本地执行/渲染包导出）、`render_worker_client.rs`（通用 HTTP 渲染客户端）、`ffmpeg.rs`（`mux_shot_audio`、`encode_image_sequence`、`trim_video`、`concat_episode_videos`）。
- 模板与伴生脚本：[build_shot.py](../resources/templates/blender/build_shot.py)、[blender_render_worker.py](../resources/worker/blender_render_worker.py)、[AGENTS.md](../resources/templates/AGENTS.md)。
- 前端：`SettingsDialog.tsx`、`SharedAssetsView.tsx`、`EpisodeWorkbench.tsx`、`RenderShotModal.tsx`、`TasksView.tsx`。

## 四、已实现与待对接说明

- **已实现**：v3 项目与分集目录、3D 资产索引与操作（替换/复制/定位/用 Blender 打开）、RMS 口型 JSON、真实音频时长反推帧数、TTS 哈希缓存、AutoDL `indextts2-v1` 与通用 `custom` HTTP TTS、Blender 3.6 探测与渲染包导出、通用 HTTP Render Worker 客户端、FFmpeg 混音与按集合并、CLI 全新命令集。
- **待对接 / 待实测**：千问 AI 平台与小云雀的独立 TTS HTTP 协议适配器尚未对接（设置页与 `models list` 中诚实标注为 `pending_adapter`）；真实云端 GPU 实例运行 `blender_render_worker.py` 与真实 Blender 3.6 GUI/无头渲染待本机安装 Blender 3.6 后实测验证。

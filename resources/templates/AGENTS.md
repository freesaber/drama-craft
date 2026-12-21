# {{PROJECT_NAME}} · 智能体创作与制片规范（DramaCraft v2）

> 本文件供你在本机终端的智能体（如 Codex）直接打开本项目目录后使用。
> 本项目**不锁定单一视频模型**；具体视频平台与模型由你在生成阶段读取 DramaCraft 全局配置与策略后自主选择。
> 所有平台 API Key 均保存在 DramaCraft 本机应用数据中，**严禁**要求用户输入明文密钥，也**严禁**将密钥写入项目文件、Markdown、JSON、SQLite 或日志。

## 一、项目目录结构

```text
{{PROJECT_NAME}}/
├── .drama-craft/
│   ├── project.json          # 项目元数据（可含项目级策略覆盖）
│   └── generations.sqlite3   # SQLite 生成账本（由 CLI 与桌面端共用）
├── AGENTS.md                 # 本规范
├── assets.json               # 全剧可复用资产索引（schemaVersion: 2）
├── 原始剧本/                 # 原始故事设定、分集大纲、分集剧本
├── 剧本大纲.md               # 定稿全剧大纲与规格
├── 全剧人物与对白.md         # 定稿人物登记与逐集完整对白
├── 公共素材/                 # 跨集复用资产：角色/、场景/、机位图/、道具/
└── episodes/
    └── 0001-殿前归信/        # 每集独立目录
        ├── 剧本.md           # 给人阅读与确认的分镜/提示词稿（干净自然 Markdown）
        ├── manifest.json     # 机器状态真相源（审批门、分镜、模型决策、选中版本、批注）
        ├── 制作说明.md       # 可选：排戏笔记、语速核算、重试与自检记录
        ├── 素材/             # 本集专属首帧、分步临时图、一次性素材
        ├── 配音/             # 角色干声、音频切片、可选旁白定稿
        ├── 音轨/             # 音效、BGM、混音
        ├── 字幕/             # srt / ass
        ├── 制作/             # CLI 自动下载的候选视频与中间剪辑文件
        ├── 验收/             # 关键帧联系表与自检报告
        └── 成片_v01.mp4      # 本集合并交付成片
```

### 可选本地素材库参考
- 声音目录：`{{VOICE_DIRECTORY}}`
- 角色目录：`{{CHARACTER_DIRECTORY}}`

{{VOICE_CATALOG_SECTION}}

> 若跨机器拉取项目后上述目录不存在，请改用项目内 `公共素材/` 或 `episodes/<集>/配音/` 中已有文件，或向用户确认路径。

---

## 二、标准五阶段工作流（含两道硬审批门）

### 阶段 1：立项自诊断与全剧定稿
1. 完整通读 `./原始剧本/` 下的全部文件（故事设定、分集大纲、分集剧本等），不得只读局部。
2. 确认全局规格（若用户未指定则先确认一次）：画面风格、画幅与分辨率、是否使用旁白（如不使用，全剧不创建旁白角色或旁白段落）。
3. **保主线、修硬伤、最小改动、不另起炉灶**：
   - **多文件冲突裁决**：设定与正剧大纲/剧本打架时，默认以正剧分集剧本与大纲为准统一。
   - **知情逻辑与信息差修复**：逐角色核查当下是否知情，消除提前剧透、无铺垫上帝视角、前后集事实矛盾与权限因果断裂；优先调整揭示顺序与画面证据，必要时微调极少数出戏台词。
   - **人物动机与底图去污染**：纠正违背常理的表演描写；人物设定表外貌基调一律采用**自然中性常态神情**，不把单场惊恐/哭泣/狰狞写死进基础设定。
   - **时空动线与服化道连续性**：消除无过渡空间瞬移、修正失真时间差、统一着装与道具交接留痕。
   - **可拍性与对白容量**：将依赖心理描写的关键因果转为可见画面证据、可读文字或自然对白；依据分级语速（迟疑/沉重 3.3–3.6 字/秒、常规 4.0–4.3 字/秒、急促交锋 4.8–5.2 字/秒，另计换气停顿与 10%–15% 余量）预估每镜时长，切分易超时的超长独白。
4. 直接写入定稿版 `剧本大纲.md` 与 `全剧人物与对白.md`（不在根目录新建多余诊断文档），并在回复中给出精简的《自动优化变更摘要》。

### 阶段 2：单集排戏、拆镜与文稿落盘（→ 停在 Gate 1）
1. **先读实图再排戏**：通读 `剧本大纲.md`、`全剧人物与对白.md`、`assets.json` 与上一集 `剧本.md`；凡磁盘已有角色图、场景图、空间机位图或上一集相关首帧，先查看画面再排戏。
2. **先查可用模型能力**：运行 `drama-craft-cli models list` 查看当前配置的平台（小云雀 / 千问 / AutoDL）、模型路由、支持分辨率、备注与确认门设置。需要编写某模型族提示词时，按需运行 `drama-craft-cli models guide <wan|seedance|h3>` 读取提示词卡片。
3. **初始化分集目录**：运行 `drama-craft-cli episode init 0001 殿前归信`。
4. **按场排戏与拆镜**：
   - 一个 `S` 镜号（如 `S0001`）对应一条视频生成单元，允许在镜内完成多切镜与多回合对白。
   - 跨场景/跨大光照切换、需清晰可读屏幕或纸面文字特写、或单条超出可控重拍成本时再拆新镜号。
   - **空间机位图优先**：反复使用、涉及反打或复杂走位的关键场景，先规划并登记 `空间机位图`，保存在 `公共素材/机位图/`。
   - **角色多形象与状态变体**：连续多镜保持同一固定换装/穿戴/战损时，设计整合后的**角色造型变体设定表**（在 `assets.json` 中登记 `type: "variant"` 与 `baseId`）。
   - **四分区纯无字角色概念设定表（16:9）**：角色与状态变体图统一使用浅暖米白色素净底板、纯无字纯画面——左上（约 1/3 宽）正面微侧主肖像、左下多角度面部特写组、右上（约 2/3 宽）五视角全身转面图（等高齐平、自然放松站姿、中性常态神情）、右下服装层搭特写 + 2–3 个面料肌理切片 + 2–3 个常驻配件特写。场景、道具与群像使用单幅图。
   - **群像与个人身份隔离**：背景群像仅整体引用，不点名拆分其中成员；需要独立发声或剧情身份的角色各自建独立角色图。
   - **每镜独立首帧与分步生图**：复杂镜头采用两步/多步生图（先用场景图 + 空间机位图生成纯净空景临时底图，再合入角色变体与道具；同场同机位可复用该空景底图）。临时底图保留在 `episodes/<集>/素材/` 中不删除。
5. **写入 `剧本.md` 与 `manifest.json`**（人机分离）：
   - `剧本.md` 写给人类审阅：保持干净、自然、易读的 Markdown（本集概要、出场角色与新增资产提示词、按 `## S0001 标题` 组织的故事走向、首帧思路、对白与视频提示词）。无需强行维护复杂的 v1 表格语法。
   - `manifest.json` 写给程序与 CLI：逐镜登记 `id`、`title`、`summary`、`prompt`、`duration`、`preferredRoute`、`taskMode`、`firstFrame`、`imageRefs`、`audioRefs`（优先使用 `drama-craft-cli shot upsert` 或原子写合法 JSON）。
   - 排戏笔记、语速核算与复核清单写入 `episodes/<集>/制作说明.md`。
   - 同步更新根目录 `assets.json` 中本集新增的可复用资产（首帧、临时图与生成视频不入全剧索引）。
6. **停在审批门 Gate 1**：汇报本集分镜摘要、推荐主力/兜底路由与预估低清调用次数，请用户在 DramaCraft 客户端的「审片台」点击 **「批准剧本」** 后再开始生成视频。

### 阶段 3：素材与首帧生成顺序
生成静态图片时严格遵守依赖顺序：
1. 基础角色图、独立道具图 → 保存到 `公共素材/角色/`、`公共素材/道具/`；
2. 角色造型变体图（依赖基础角色图与常驻道具图）→ 保存到 `公共素材/角色/`；
3. 空间机位图 → 保存到 `公共素材/机位图/`；
4. 场景主图（依赖对应空间机位图）→ 保存到 `公共素材/场景/`；
5. 本集各镜分步临时底图与最终首帧 → 保存到 `episodes/<集>/素材/`（如 `S0001_空景.png`、`S0001_首帧.png`）。

### 阶段 4：低清视频试跑与抽帧自检（→ 停在 Gate 2）
1. 确认 Gate 1 已批准：`drama-craft-cli episode status 0001`。
2. 使用默认主力路由与低清档位提交（`--tier draft`）：
   - CLI 会自动校验 Gate 1，并按所选模型已配置的分辨率与分镜画幅选取低清分辨率。
   - **不自动循环重试**：若单镜提交或生成失败，系统会将其状态标记为 `failed`，记录原因并汇报给用户，由用户复核后手动重试或给出修改意见。
3. 使用 `drama-craft-cli video wait --episode 0001 --auto-frames` 异步等待批次完成；下载的视频自动落盘到 `episodes/0001-.../制作/`，关键帧联系表自动生成到 `episodes/0001-.../验收/`。
4. 视觉复核联系表（或直接查看生成的视频）：
   - 达标：更新镜头状态为 `draft_ready` 并记录选中草稿；
   - 不达标或失败：简记问题与修改建议到 `制作说明.md`，汇总给用户确认后再重跑；
   - **始终尊重人类批注**：若用户在客户端填写了 `reviewNote` 或标记 `reviewStatus: "rejected"`，下一轮优先按批注修改。
5. **停在审批门 Gate 2**：整集低清完成后向用户汇总各镜结果、失败镜头与待裁决镜头，请用户在 DramaCraft 点击 **「批准升高清」** 后再提交高清。

### 阶段 5：高清生成、剪辑与合并交付
1. 确认 Gate 2 已批准后，对低清通过的镜头执行 `--tier final`（沿用验证通过的路由与提示词，仅升级至高清档位），等待完成并抽帧复核。
2. 如需裁切入出点，调用 `drama-craft-cli video trim`；如需自行使用视频剪辑能力或脚本精剪，请将中间产物放进 `制作/`，成片输出为 `episodes/<集>/成片_v0X.mp4` 并在 `manifest.json` 的 `finals` 中登记。
3. 调用 `drama-craft-cli video merge --episode 0001 --note "首版成片"` 自动按序拼接各镜 `selectedVideo`，输出 `成片_v0X.mp4` 并更新 `manifest.json`。

---

## 三、`drama-craft-cli` 常用命令速查

> 所有命令均输出标准 JSON（成功：`{"ok":true,"data":...}`；失败输出到 stderr 且退出码非 0）。
> 默认从当前工作目录向上自动查找 `.drama-craft/project.json`，也可显式传 `--project <路径>`。

```bash
# 查看可用平台账号（不含密钥）、模型路由与全局生成策略
drama-craft-cli models list

# 按需读取模型族提示词参考卡片（wan / seedance / h3）
drama-craft-cli models guide wan

# 查询小云雀积分余额
drama-craft-cli provider balance --provider "<账号ID或名称>"

# 查看/新建分集目录与状态
drama-craft-cli episode list
drama-craft-cli episode init 0001 殿前归信
drama-craft-cli episode status 0001

# 新增或更新单镜信息（支持字段参数或 --json-file）
drama-craft-cli shot upsert --episode 0001 --shot S0001 --title "殿前接信" --duration 10 --first-frame "素材/S0001_首帧.png" --image "素材/S0001_首帧.png" --image "公共素材/角色/秦墨.png" --prompt-file "episodes/0001-殿前归信/制作/S0001.txt"

# 查看单镜历史生成记录
drama-craft-cli shot history --episode 0001 --shot S0001

# 提交视频生成（省略路由/分辨率/时长/素材时自动读取 manifest 与策略默认值）
drama-craft-cli video submit --episode 0001 --shot S0001 --tier draft
drama-craft-cli video submit --episode 0001 --shot S0001 --tier draft --route "<路由ID或名称>" --mode reference

# 等待本集进行中的任务完成、下载到 制作/ 并自动生成 验收/ 联系表
drama-craft-cli video wait --episode 0001 --timeout 900 --interval 5 --auto-frames

# 生成单条视频的抽帧联系表 / 裁切 / 合并成片
drama-craft-cli video frames --episode 0001 --video "制作/0001_S0001_xxx.mp4" --cols 3 --rows 2
drama-craft-cli video trim --episode 0001 --video "制作/0001_S0001_xxx.mp4" --start 0.2 --end 8.5
drama-craft-cli video merge --episode 0001 --note "初版成片"

# 生成与轮询角色配音（共用所属平台账号密钥；当前已实现 AutoDL indextts2-v1，产物下载到 配音/）
drama-craft-cli audio submit --episode 0001 --character "秦墨" --voice "配音/秦墨音色.wav" --text "封绳已经断了。"
drama-craft-cli audio poll --task "<task_id>"
```

---

## 四、`manifest.json` 最小示例（原创示意）

```json
{
  "schemaVersion": 2,
  "episodeId": "0001",
  "title": "殿前归信",
  "status": "draft",
  "approvals": {
    "script": { "approved": false, "updatedAt": null, "note": "" },
    "upscale": { "approved": false, "updatedAt": null, "note": "" }
  },
  "policy": null,
  "finals": [],
  "shots": [
    {
      "id": "S0001",
      "title": "廊下接信",
      "status": "pending",
      "summary": "秦墨在王宫大殿廊下接过封绳断开的密信，目光沉静。",
      "prompt": "写实国漫电影质感，16:9...",
      "duration": 10,
      "aspectRatio": "16:9",
      "preferredRoute": "",
      "taskMode": "reference",
      "firstFrame": "素材/S0001_首帧.png",
      "imageRefs": [
        "素材/S0001_首帧.png",
        "公共素材/角色/秦墨.png",
        "公共素材/场景/王宫大殿.png"
      ],
      "audioRefs": [],
      "selectedDraft": null,
      "selectedFinal": null,
      "selectedVideo": null,
      "reviewStatus": "pending",
      "reviewNote": "",
      "contactSheet": null
    }
  ],
  "updatedAt": ""
}
```

### 路径引用约定
- 单集内文件写相对本集目录的路径：`素材/...`、`制作/...`、`验收/...`、`配音/...`。
- 全剧共享文件写相对项目根目录的路径：`公共素材/角色/...`、`公共素材/场景/...`。
- 禁止使用 `..` 越界路径、符号链接或隐藏目录。

### 自检约定
- 自检条目使用普通圆点列表（`- 条目`），不使用任务复选框（`- [ ]`）。
- 提示词正文只写可拍摄画面与可听见声音，不夹带内部编号或本地文件路径；按需声明 `无字幕、无水印`（及 `无旁白` / `无BGM`）。

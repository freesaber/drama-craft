// Keep product copy here so UI strings stay centralized and clean.
export const ui = {
  episodeData: {
    noVoice: "未绑定音色",
    noImage: "暂无缩略图",
    voice: "绑定音色",
  },
  brand: "剧匠",
  workbench: "3D + TTS 创作工作台",
  local: "本地优先",
  create: "创建项目",
  open: "打开项目目录",
  recent: "项目列表",
  noRecent: "暂无项目",
  searchProjects: "搜索项目名称或路径",
  noProjectMatch: "没有符合搜索条件的项目。",
  projectListResult: (count: number) => `${count} 个项目`,
  choose: "选择目录",
  cancel: "取消",
  confirm: "确认",
  save: "保存",
  projectName: "项目名称",
  directoryPath: "目录路径",
  projectActions: "操作",
  pathCopied: "路径已复制",
  browser: "浏览器仅用于界面预览。请运行桌面客户端以读写本地项目。",
  home: "返回项目首页",
  assets: "资产引用",
  missing: "未在本机",
  available: "文件存在",
  decodeError: "客户端无法预览此格式，可用系统应用或 Blender 打开。",
  conflict: "文件已在外部更新。当前编辑内容已保留，请先备份或重新加载最新版本。",
  labels: {
    episodeStatus: (status: string) =>
      ({
        draft: "制作中",
        merged: "已合片",
        completed: "已完成",
      })[status.toLowerCase()] ?? status,
    shotStatus: (status: string) =>
      ({
        pending: "待装配",
        assembled: "已装配",
        bundled: "已导出渲染包",
        preview_ready: "预览就绪",
        final_ready: "成品就绪",
        failed: "失败",
        discarded: "已弃用",
      })[status.toLowerCase()] ?? status,
    reviewStatus: (status: string) => {
      if (status === "approved") return "已通过";
      if (status === "rejected") return "需修改";
      return "待审";
    },
    backend: (backend?: string | null) =>
      ({
        assemble: "本地装配 (.blend)",
        local_workbench: "本地白模预览",
        local_eevee: "本地 EEVEE",
        bundle_export: "导出渲染包",
        http_worker: "云端 Worker",
        import: "手动导入",
      })[(backend ?? "").toLowerCase()] ?? (backend || "—"),
    engine: (engine?: string | null) =>
      ({
        workbench: "Workbench",
        eevee: "EEVEE",
        cycles: "Cycles",
        external: "外部渲染",
      })[(engine ?? "").toLowerCase()] ?? (engine || "—"),
    tier: (tier?: string | null) =>
      ({
        assemble: "装配",
        bundle: "渲染包",
        preview: "预览",
        final: "成品",
      })[(tier ?? "").toLowerCase()] ?? (tier || "—"),
    platform: (platform?: string | null) =>
      ({
        autodl: "AutoDL",
        qianwen: "千问 AI 平台",
        xiaoyunque: "小云雀",
        custom: "通用 HTTP",
        manual: "手动导入",
      })[(platform ?? "").toLowerCase()] ?? (platform || "—"),
    adapterStatus: (status?: string | null) =>
      ({
        ready: "可用",
        missing_endpoint: "待填地址",
        pending_adapter: "待对接协议",
      })[(status ?? "").toLowerCase()] ?? (status || "—"),
    assetType: (t?: string | null) =>
      ({
        character: "角色",
        scene: "场景",
        prop: "道具",
        motion: "动作",
        texture: "贴图",
        voice: "音色",
      })[(t ?? "").toLowerCase()] ?? (t || "其他"),
    jobStatus: (status: string) =>
      ({
        queued: "排队中",
        submitted: "已提交",
        running: "执行中",
        processing: "执行中",
        completed: "已完成",
        success: "已完成",
        succeeded: "已完成",
        exported: "已导出",
        imported: "已导入",
        failed: "失败",
        error: "失败",
        cancelled: "已取消",
        canceled: "已取消",
        download_failed: "下载失败",
        pending: "待生成",
      })[status.toLowerCase()] ?? status,
  },
  generation: {
    durationLabel: (duration: number) => `${duration.toFixed(2)}s`,
    trim: "裁切",
    trimStage: "画面",
    trimTimeline: "入点出点时间轴",
    trimIn: "入点",
    trimOut: "出点",
    trimCurrent: "当前位置",
    trimSeekIn: "定位入点",
    trimSeekOut: "定位出点",
    trimAtIn: "已到入点",
    trimAtOut: "已到出点",
    trimHint: "点击时间轴定位 · 拖动两端控制杆裁切 · I / O 设点",
    trimOverwrite: "保存后将覆盖当前视频文件，不另存副本。",
    exportFrame: "导出当前帧",
    exportTailFrame: "导出尾帧",
    exportingFrame: "正在导出…",
    frameExported: (filename: string) => `已导出：${filename}`,
    trimming: "正在裁切…",
    videoTrimmed: "已裁切并覆盖原文件",
    taskId: "任务编号",
    createdAt: "创建时间",
    submittedPrompt: "参数摘要",
    status: (status: string) => ui.labels.jobStatus(status),
  },
  videoPlayer: {
    notVideo: "所选文件不是视频",
  },
  audioPlayer: {
    notAudio: "所选文件不是音频",
  },
  frameGallery: {
    close: "关闭",
  },
  errors: {
    unknown: "操作失败，请重试。",
  },
};

import type {
  ApiPlatformType,
  ApiProfile,
  GenerationPolicy,
  GenerationProviderBinding,
  GenerationSettings,
  PlatformAccount,
  ProjectVideoModel,
  SupportedVideoModel,
} from "./types";

export const DEFAULT_GENERATION_POLICY: GenerationPolicy = {
  primaryRouteId: "",
  fallbackRouteIds: [],
  defaultAudioRouteId: "",
  draftResolution: "480p横(16:9)",
  finalResolution: "1080p横(16:9)",
  maxDraftAttempts: 3,
  maxFinalAttempts: 2,
  maxEpisodeJobs: 60,
  requireScriptApproval: false,
  requireUpscaleApproval: false,
};

export const PROJECT_VIDEO_MODELS: {
  id: ProjectVideoModel;
  label: string;
  shortLabel: string;
  description: string;
  supported: boolean;
}[] = [
  {
    id: "h3",
    label: "H3（MiniMax H3）",
    shortLabel: "H3",
    description:
      "采用 MiniMax H3 六节结构与 <Picture N> / <d> 提示词范式，可在 AutoDL、小云雀等兼容平台运行",
    supported: true,
  },
  {
    id: "wan",
    label: "Wan（HappyWan / Wan 3.0）",
    shortLabel: "Wan",
    description:
      "采用中文自然语言分镜与 @图N / @音频N 提示词范式，可在千问 AI 平台、小云雀等兼容平台运行",
    supported: true,
  },
  {
    id: "seedance",
    label: "Seedance（Seedance 2.0 / 2.5）",
    shortLabel: "Seedance",
    description:
      "采用 Seedance 中文分镜与 @图N / @音频N 提示词范式，可在小云雀等兼容平台运行",
    supported: true,
  },
];

export function normalizeProjectVideoModel(
  model?: string | null,
): SupportedVideoModel {
  const key = model?.trim().toLowerCase();
  if (key === "wan") return "wan";
  if (key === "seedance") return "seedance";
  return "h3";
}

export function projectModelLabel(model?: string | null): string {
  const key = (model ?? "h3").trim().toLowerCase();
  if (key === "wan") return "Wan（HappyWan / Wan 3.0）";
  if (key === "seedance") return "Seedance（Seedance 2.0 / 2.5）";
  return "H3（MiniMax H3）";
}

export function projectModelBadge(model?: string | null): string {
  const key = (model ?? "h3").trim().toLowerCase();
  if (key === "wan") return "Wan";
  if (key === "seedance") return "Seedance";
  return "H3";
}

export function inferDefaultFamiliesForProfile(
  platform: ApiPlatformType,
  model = "",
): ProjectVideoModel[] {
  if (platform === "qianwen") return ["wan"];
  if (platform === "xiaoyunque") {
    const lower = model.trim().toLowerCase();
    if (lower.startsWith("minimax")) return ["h3"];
    if (lower.startsWith("wan")) return ["wan"];
    return ["seedance"];
  }
  return ["h3"];
}

export function profileForVideoBinding(
  profiles: readonly ApiProfile[],
  binding: GenerationProviderBinding | null | undefined,
): ApiProfile | undefined {
  if (!binding) return undefined;
  const matching = profiles.filter(
    (profile) => profile.submitUrl === binding.submitUrl,
  );
  return (
    matching.find((profile) => profile.id === binding.profileId) ??
    (matching.length === 1 ? matching[0] : undefined)
  );
}

export function providerForRoute(
  settings: Pick<GenerationSettings, "providers">,
  profile: Pick<ApiProfile, "providerId"> | undefined,
): PlatformAccount | undefined {
  if (!profile?.providerId) return undefined;
  return settings.providers.find(
    (provider) => provider.id === profile.providerId,
  );
}

export function routeDisplayName(
  profile: ApiProfile | undefined,
  provider?: PlatformAccount,
): string {
  if (!profile) return "";
  const name = profile.name.trim();
  const providerName = provider?.name.trim();
  return providerName ? `[${providerName}] ${name}` : name;
}

export function videoApiName(
  submitUrl: string | undefined,
  profile: ApiProfile | undefined,
  provider?: PlatformAccount,
): string {
  if (!submitUrl) return "";
  const formatted = routeDisplayName(profile, provider);
  if (formatted) return formatted;
  try {
    const url = new URL(submitUrl);
    return url.pathname.split("/").filter(Boolean).at(-1) ?? url.hostname;
  } catch {
    return "";
  }
}

export const API_PLATFORM_TYPES: { id: ApiPlatformType; label: string }[] = [
  { id: "autodl", label: "AutoDL" },
  { id: "qianwen", label: "千问 AI 平台" },
  { id: "xiaoyunque", label: "小云雀" },
];

export const PLATFORM_ENDPOINT_PRESETS: Record<
  ApiPlatformType,
  { id: string; billingMode: string; label: string; baseUrl: string }[]
> = {
  autodl: [
    {
      id: "autodl_official",
      billingMode: "",
      label: "AutoDL 官方默认",
      baseUrl: "https://autodl.art",
    },
  ],
  qianwen: [
    {
      id: "qianwen_payg",
      billingMode: "payg",
      label: "按量付费（sk-ws-...）",
      baseUrl: "https://maas.qianwenaiapi.com/api/v1",
    },
    {
      id: "qianwen_token_plan",
      billingMode: "token_plan",
      label: "Token Plan 套餐（sk-sp-...）",
      baseUrl: "https://token-plan.maas.qianwenaiapi.com/api/v1",
    },
  ],
  xiaoyunque: [
    {
      id: "xiaoyunque_official",
      billingMode: "",
      label: "小云雀官方默认",
      baseUrl: "https://xyq.jianying.com",
    },
  ],
};

const RES_480P_H = "480p横(864*480)";
const RES_480P_V = "480p竖(480*864)";
const RES_768P_H = "768p横(1376*768)";
const RES_768P_V = "768p竖(768*1376)";
const RES_1440P_V = "1440p竖(1440*2560)";
const RES_1440P_H = "1440p横(2560*1440)";

export const HAPPYWAN_DEFAULT_RESOLUTIONS = [
  "480P横(16:9)",
  "720P横(16:9)",
  "1080P横(16:9)",
  "480P竖(9:16)",
  "720P竖(9:16)",
  "1080P竖(9:16)",
  "480P自适应(adaptive)",
  "720P自适应(adaptive)",
  "1080P自适应(adaptive)",
] as const;

export const HAPPYWAN_MODEL_OPTIONS = [
  "happywan",
  "happywan-prime",
  "wan3.0-video",
  "wan3.0-video-prime",
] as const;

export const XIAOYUNQUE_MODEL_OPTIONS = [
  "Seedance_2.6",
  "Seedance_2.6_Flash",
  "Seedance_2.5_flash",
  "Seedance_2.5_draft",
  "Seedance_2.5",
  "MiniMax-H3",
  "MiniMax-H3-Max",
  "wan3.0",
  "seedance2.0_vision",
  "seedance2.0_fast_vision",
  "Seedance_2.0_mini",
  "Seedance_2.0_mini_lite",
  "happyhorse-1.1",
] as const;

export const XIAOYUNQUE_480P_RESOLUTIONS = [
  "480p横(16:9)",
  "480p竖(9:16)",
] as const;

export const XIAOYUNQUE_RESOLUTION_TIERS = ["480p", "720p", "1080p"] as const;
export type XiaoyunqueResolutionTier =
  (typeof XIAOYUNQUE_RESOLUTION_TIERS)[number];

export const XIAOYUNQUE_RATIO_OPTIONS = [
  { value: "16:9", label: "16:9 横屏" },
  { value: "9:16", label: "9:16 竖屏" },
  { value: "4:3", label: "4:3" },
  { value: "3:4", label: "3:4" },
  { value: "1:1", label: "1:1" },
] as const;
export type XiaoyunqueRatioOption =
  (typeof XIAOYUNQUE_RATIO_OPTIONS)[number]["value"];

export function formatXiaoyunqueResolutionOption(
  resolution: XiaoyunqueResolutionTier,
  ratio: XiaoyunqueRatioOption,
): string {
  if (ratio === "16:9") return `${resolution}横(16:9)`;
  if (ratio === "9:16") return `${resolution}竖(9:16)`;
  return `${resolution}(${ratio})`;
}

export function extractXiaoyunqueResolutionMatrix(raw: string): {
  resolutions: XiaoyunqueResolutionTier[];
  ratios: XiaoyunqueRatioOption[];
} {
  const items = tryParseResolutionsJson(raw);
  const resSet = new Set<XiaoyunqueResolutionTier>();
  const ratioSet = new Set<XiaoyunqueRatioOption>();
  for (const item of items) {
    const parsed = parseXiaoyunqueResolution(item);
    if (!parsed) continue;
    resSet.add(parsed.resolution);
    if (
      XIAOYUNQUE_RATIO_OPTIONS.some((opt) => opt.value === parsed.ratio)
    ) {
      ratioSet.add(parsed.ratio as XiaoyunqueRatioOption);
    }
  }
  return {
    resolutions: XIAOYUNQUE_RESOLUTION_TIERS.filter((r) => resSet.has(r)),
    ratios: XIAOYUNQUE_RATIO_OPTIONS.map((o) => o.value).filter((r) =>
      ratioSet.has(r),
    ),
  };
}

export function buildXiaoyunqueResolutionsJson(
  resolutions: readonly XiaoyunqueResolutionTier[],
  ratios: readonly XiaoyunqueRatioOption[],
): string {
  const orderedRes = XIAOYUNQUE_RESOLUTION_TIERS.filter((r) =>
    resolutions.includes(r),
  );
  const orderedRatios = XIAOYUNQUE_RATIO_OPTIONS.map((o) => o.value).filter(
    (r) => ratios.includes(r),
  );
  const list: string[] = [];
  for (const ratio of orderedRatios) {
    for (const resolution of orderedRes) {
      list.push(formatXiaoyunqueResolutionOption(resolution, ratio));
    }
  }
  return list.length ? formatResolutionsJson(list) : "";
}

export function addDaysToIsoDate(days: number, baseDate = new Date()): string {
  const target = new Date(
    baseDate.getFullYear(),
    baseDate.getMonth(),
    baseDate.getDate() + days,
  );
  const y = target.getFullYear();
  const m = String(target.getMonth() + 1).padStart(2, "0");
  const d = String(target.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

export type ProviderKeyExpiryStatus =
  | { state: "none" }
  | { state: "expired"; date: string; daysOverdue: number }
  | { state: "expiring"; date: string; daysLeft: number }
  | { state: "valid"; date: string; daysLeft: number };

export function providerKeyExpiryStatus(
  keyExpiresAt?: string | null,
  today = new Date(),
): ProviderKeyExpiryStatus {
  const trimmed = (keyExpiresAt ?? "").trim();
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(trimmed);
  if (!match) return { state: "none" };
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const expiryUtc = Date.UTC(year, month - 1, day);
  const todayUtc = Date.UTC(
    today.getFullYear(),
    today.getMonth(),
    today.getDate(),
  );
  const diffDays = Math.round((expiryUtc - todayUtc) / 86_400_000);
  if (diffDays < 0) {
    return { state: "expired", date: trimmed, daysOverdue: -diffDays };
  }
  if (diffDays <= 3) {
    return { state: "expiring", date: trimmed, daysLeft: diffDays };
  }
  return { state: "valid", date: trimmed, daysLeft: diffDays };
}

export const XIAOYUNQUE_DEFAULT_RESOLUTIONS = [
  "480p横(16:9)",
  "720p横(16:9)",
  "480p竖(9:16)",
  "720p竖(9:16)",
] as const;

export const XIAOYUNQUE_1080P_RESOLUTIONS = [
  "480p横(16:9)",
  "720p横(16:9)",
  "1080p横(16:9)",
  "480p竖(9:16)",
  "720p竖(9:16)",
  "1080p竖(9:16)",
] as const;

export function parseXiaoyunqueResolution(
  raw: string,
): { resolution: "480p" | "720p" | "1080p"; ratio: string } | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const lower = trimmed.toLowerCase();
  const resolution = lower.startsWith("1080p")
    ? "1080p"
    : lower.startsWith("720p")
      ? "720p"
      : lower.startsWith("480p")
        ? "480p"
        : null;
  if (!resolution) return null;
  const paren = /[(（]([^)）]+)[)）]/.exec(trimmed);
  const dash = trimmed.includes("-") ? trimmed.split("-")[1] : undefined;
  const inner = (paren?.[1] ?? dash)?.trim().toLowerCase();
  const validRatios = new Set(["16:9", "9:16", "4:3", "3:4", "1:1"]);
  if (inner !== undefined) {
    return validRatios.has(inner) ? { resolution, ratio: inner } : null;
  }
  if (
    trimmed.includes("横") ||
    lower === "480p" ||
    lower === "720p" ||
    lower === "1080p"
  ) {
    return { resolution, ratio: "16:9" };
  }
  if (trimmed.includes("竖")) return { resolution, ratio: "9:16" };
  return null;
}

export function parseHappyWanResolution(
  raw: string,
): { resolution: "480P" | "720P" | "1080P"; ratio: string } | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const upper = trimmed.toUpperCase();
  const resolution = upper.startsWith("1080P")
    ? "1080P"
    : upper.startsWith("720P")
      ? "720P"
      : upper.startsWith("480P")
        ? "480P"
        : null;
  if (!resolution) return null;
  const paren = /[(（]([^)）]+)[)）]/.exec(trimmed);
  const dash = trimmed.includes("-") ? trimmed.split("-")[1] : undefined;
  const inner = (paren?.[1] ?? dash)?.trim().toLowerCase();
  const validRatios = new Set([
    "adaptive",
    "21:9",
    "16:9",
    "4:3",
    "1:1",
    "3:4",
    "9:16",
  ]);
  if (inner !== undefined) {
    const ratio = inner === "自适应" ? "adaptive" : inner;
    return validRatios.has(ratio) ? { resolution, ratio } : null;
  }
  if (trimmed.includes("横")) return { resolution, ratio: "16:9" };
  if (trimmed.includes("竖")) return { resolution, ratio: "9:16" };
  if (
    trimmed.includes("自适应") ||
    upper === "480P" ||
    upper === "720P" ||
    upper === "1080P"
  ) {
    return { resolution, ratio: "adaptive" };
  }
  return null;
}

export function formatResolutionsJson(values: readonly string[]): string {
  return JSON.stringify([...values]);
}

export function compactResolutionsJson(raw: string): string {
  if (!raw.trim()) return "";
  try {
    return formatResolutionsJson(parseResolutionsJson(raw));
  } catch {
    return raw.trim();
  }
}

export function parseResolutionsJson(raw: string): string[] {
  const trimmed = raw.trim();
  if (!trimmed) return [];
  const parsed = JSON.parse(trimmed) as unknown;
  if (!Array.isArray(parsed)) throw new Error("分辨率列表须为有效的数组格式");
  const values = parsed.map((item) => {
    if (typeof item !== "string" || !item.trim())
      throw new Error("分辨率列表每一项不能为空");
    return item.trim();
  });
  return [...new Set(values)];
}

export function tryParseResolutionsJson(raw: string): string[] {
  try {
    return parseResolutionsJson(raw);
  } catch {
    return [];
  }
}

/** Strip pixel/ratio suffix so `480p横` and `480p横(864*480)` share a key. */
export function resolutionLabelKey(value: string): string {
  const shot = value.trim();
  const index = shot.search(/[(（]/);
  return (index >= 0 ? shot.slice(0, index) : shot).trim();
}

/**
 * Map a stored label onto the current API list when they share a key
 * (or equivalent HappyWan tier+ratio).
 * Returns null when the value cannot be uniquely aligned.
 */
export function alignResolutionOption(
  value: string,
  resolutions: readonly string[],
): string | null {
  const shot = value.trim();
  const list = resolutions.map((item) => item.trim()).filter(Boolean);
  if (!shot || !list.length) return null;
  const exact = list.find((item) => item === shot);
  if (exact) return exact;
  const exactCi = list.find(
    (item) => item.toLowerCase() === shot.toLowerCase(),
  );
  if (exactCi) return exactCi;
  const key = resolutionLabelKey(shot).toLowerCase();
  if (key) {
    const keyed = list.filter(
      (item) => resolutionLabelKey(item).toLowerCase() === key,
    );
    if (keyed.length === 1) return keyed[0];
    if (keyed.length > 1)
      return keyed.find((item) => /[(（]/.test(item)) ?? keyed[0];
  }
  const parsed = parseHappyWanResolution(shot);
  if (parsed) {
    const matched = list.find((item) => {
      const candidate = parseHappyWanResolution(item);
      return (
        candidate !== null &&
        candidate.resolution === parsed.resolution &&
        candidate.ratio === parsed.ratio
      );
    });
    if (matched) return matched;
  }
  return null;
}

/** Map a document label like `480p横` or `720p横` onto the current API resolution list. */
export function matchConfiguredResolution(
  value: string,
  resolutions: readonly string[],
  fallback = "",
): string {
  const shot = value.trim();
  const list = resolutions.map((item) => item.trim()).filter(Boolean);
  if (!list.length) return shot || fallback;
  if (!shot) return fallback || list[0];
  return alignResolutionOption(shot, list) ?? (fallback || list[0]);
}

const H3_STANDARD_RESOLUTIONS = [
  "480p横",
  "480p竖",
  "768p横",
  "768p竖",
  "960p横",
  "960p竖",
] as const;

/** AutoDL 工作流各自的 resolution / seed 预设。 */
export const AUTODL_RESOLUTION_PRESETS = [
  {
    id: "minimax_h3_zm_u30",
    label: "minimax_h3_zm_u30",
    resolutions: H3_STANDARD_RESOLUTIONS,
    defaultSeed: "548628410878779",
  },
  {
    id: "minimax_h3_adl_int8",
    label: "minimax_h3_adl_int8（极速）",
    resolutions: H3_STANDARD_RESOLUTIONS,
    defaultSeed: "",
  },
  {
    id: "minimax_h3_803",
    label: "minimax_h3_803",
    resolutions: [
      RES_480P_V,
      RES_768P_V,
      "1088p竖(1088*1920)",
      RES_1440P_V,
      RES_480P_H,
      RES_768P_H,
      "1088p横(1920*1088)",
      RES_1440P_H,
    ],
    defaultSeed: "803",
  },
  {
    id: "minimax_h3_zm_u24",
    label: "minimax_h3_zm_u24",
    resolutions: H3_STANDARD_RESOLUTIONS,
    defaultSeed: "683072603085674",
  },
  {
    id: "minimax_h3_image_audio_to_video_v2_15s",
    label: "minimax_h3_image_audio_to_video_v2_15s",
    resolutions: H3_STANDARD_RESOLUTIONS,
    defaultSeed: "731242627237534",
  },
] as const;

export type AutodlPreset = (typeof AUTODL_RESOLUTION_PRESETS)[number];

/** AutoDL 音频（ComfyUI 工作流）预设 */
export const AUTODL_AUDIO_PRESETS = [
  {
    id: "indextts2-v1",
    label: "indextts2-v1（IndexTTS2 语音合成）",
    workflow: "indextts2-v1",
  },
] as const;

/** 千问 AI 平台音频模型（共用千问 API Key，支持原生语音合成与参考音色复刻） */
export const QIANWEN_AUDIO_OPTIONS = [
  "qwen-audio-3.1-tts-next",
  "qwen-audio-3.1-tts-plus",
  "qwen-audio-3.1-tts-flash",
  "qwen-audio-3.0-tts-flash",
  "qwen3.8-omni-flash",
] as const;

export function audioApiProfile(
  id: string,
  name: string,
  platform: ApiPlatformType,
  providerId: string,
  baseUrl: string,
  workflowOrModel = "",
): ApiProfile {
  const origin = baseUrl.replace(/\/+$/, "");
  if (platform === "autodl") {
    const wf = workflowOrModel.trim() || "indextts2-v1";
    const root = origin || "https://autodl.art";
    return {
      id,
      name: name || wf,
      type: "autodl",
      modality: "audio",
      providerId,
      modelFamilies: [],
      submitUrl: `${root}/api/v1/comfyui/comfyui_workflow/${wf}`,
      queryUrl: `${root}/api/v1/comfyui/comfyui_workflow/result/{task_id}`,
      uploadUrl: "",
      resolutions: "",
      defaultSeed: "",
      model: "",
      audio: true,
      watermark: false,
      promptExtend: false,
      hasAuthorization: false,
      notes: "",
      tags: [],
    };
  }
  const model =
    workflowOrModel.trim() ||
    (platform === "qianwen" ? "qwen-audio-3.1-tts-flash" : "");
  const qianwenRoot = origin || "https://maas.qianwenaiapi.com/api/v1";
  return {
    id,
    name: name || model || "音频模型",
    type: platform,
    modality: "audio",
    providerId,
    modelFamilies: [],
    submitUrl:
      platform === "qianwen"
        ? `${qianwenRoot}/services/audio/tts/SpeechSynthesizer`
        : "",
    queryUrl: "",
    uploadUrl: "",
    resolutions: "",
    defaultSeed: "",
    model,
    audio: true,
    watermark: false,
    promptExtend: false,
    hasAuthorization: false,
    notes: "",
    tags: [],
  };
}

/** 千问 AI 平台模型预设 */
export const QIANWEN_PRESETS = [
  {
    id: "happywan",
    label: "happywan（标准版 · 2—45s）",
    model: "happywan",
    modelFamilies: ["wan"] as ProjectVideoModel[],
    resolutions: HAPPYWAN_DEFAULT_RESOLUTIONS,
    promptExtend: false,
  },
  {
    id: "happywan_prime",
    label: "happywan-prime（优速版 · 2—45s）",
    model: "happywan-prime",
    modelFamilies: ["wan"] as ProjectVideoModel[],
    resolutions: HAPPYWAN_DEFAULT_RESOLUTIONS,
    promptExtend: false,
  },
  {
    id: "wan30_video",
    label: "wan3.0-video（标准版 · 2—30s）",
    model: "wan3.0-video",
    modelFamilies: ["wan"] as ProjectVideoModel[],
    resolutions: HAPPYWAN_DEFAULT_RESOLUTIONS,
    promptExtend: true,
  },
  {
    id: "wan30_video_prime",
    label: "wan3.0-video-prime（优速版 · 2—30s）",
    model: "wan3.0-video-prime",
    modelFamilies: ["wan"] as ProjectVideoModel[],
    resolutions: HAPPYWAN_DEFAULT_RESOLUTIONS,
    promptExtend: true,
  },
] as const;

export type QianwenPreset = (typeof QIANWEN_PRESETS)[number];

/** 小云雀平台沉浸式短片模型预设（对应 API 文档「3. 生成沉浸式短片视频」） */
export const XIAOYUNQUE_PRESETS = [
  {
    id: "xyq_seedance_26",
    label: "Seedance_2.6",
    model: "Seedance_2.6",
    modelFamilies: ["seedance"] as ProjectVideoModel[],
    resolutions: XIAOYUNQUE_DEFAULT_RESOLUTIONS,
  },
  {
    id: "xyq_seedance_26_flash",
    label: "Seedance_2.6_Flash（快速）",
    model: "Seedance_2.6_Flash",
    modelFamilies: ["seedance"] as ProjectVideoModel[],
    resolutions: XIAOYUNQUE_DEFAULT_RESOLUTIONS,
  },
  {
    id: "xyq_seedance_25_flash",
    label: "Seedance_2.5_flash（最高 720p）",
    model: "Seedance_2.5_flash",
    modelFamilies: ["seedance"] as ProjectVideoModel[],
    resolutions: XIAOYUNQUE_DEFAULT_RESOLUTIONS,
  },
  {
    id: "xyq_seedance_25_draft",
    label: "Seedance_2.5_draft（480p 样片）",
    model: "Seedance_2.5_draft",
    modelFamilies: ["seedance"] as ProjectVideoModel[],
    resolutions: XIAOYUNQUE_480P_RESOLUTIONS,
  },
  {
    id: "xyq_seedance_25",
    label: "Seedance_2.5（VIP · 30图/10音）",
    model: "Seedance_2.5",
    modelFamilies: ["seedance"] as ProjectVideoModel[],
    resolutions: XIAOYUNQUE_DEFAULT_RESOLUTIONS,
  },
  {
    id: "xyq_minimax_h3",
    label: "MiniMax-H3（VIP）",
    model: "MiniMax-H3",
    modelFamilies: ["h3"] as ProjectVideoModel[],
    resolutions: XIAOYUNQUE_DEFAULT_RESOLUTIONS,
  },
  {
    id: "xyq_minimax_h3_max",
    label: "MiniMax-H3-Max（VIP）",
    model: "MiniMax-H3-Max",
    modelFamilies: ["h3"] as ProjectVideoModel[],
    resolutions: XIAOYUNQUE_DEFAULT_RESOLUTIONS,
  },
  {
    id: "xyq_wan30",
    label: "wan3.0（VIP）",
    model: "wan3.0",
    modelFamilies: ["wan"] as ProjectVideoModel[],
    resolutions: XIAOYUNQUE_DEFAULT_RESOLUTIONS,
  },
  {
    id: "xyq_happyhorse_11",
    label: "happyhorse-1.1（VIP）",
    model: "happyhorse-1.1",
    modelFamilies: [] as ProjectVideoModel[],
    resolutions: XIAOYUNQUE_DEFAULT_RESOLUTIONS,
  },
  {
    id: "xyq_seedance_20_vision",
    label: "seedance2.0_vision（VIP · 支持1080p）",
    model: "seedance2.0_vision",
    modelFamilies: ["seedance"] as ProjectVideoModel[],
    resolutions: XIAOYUNQUE_1080P_RESOLUTIONS,
  },
  {
    id: "xyq_seedance_20_fast_vision",
    label: "seedance2.0_fast_vision（VIP）",
    model: "seedance2.0_fast_vision",
    modelFamilies: ["seedance"] as ProjectVideoModel[],
    resolutions: XIAOYUNQUE_DEFAULT_RESOLUTIONS,
  },
  {
    id: "xyq_seedance_20_mini",
    label: "Seedance_2.0_mini（VIP）",
    model: "Seedance_2.0_mini",
    modelFamilies: ["seedance"] as ProjectVideoModel[],
    resolutions: XIAOYUNQUE_DEFAULT_RESOLUTIONS,
  },
  {
    id: "xyq_seedance_20_mini_lite",
    label: "Seedance_2.0_mini_lite（非VIP）",
    model: "Seedance_2.0_mini_lite",
    modelFamilies: ["seedance"] as ProjectVideoModel[],
    resolutions: XIAOYUNQUE_DEFAULT_RESOLUTIONS,
  },
] as const;

export type XiaoyunquePreset = (typeof XIAOYUNQUE_PRESETS)[number];

export function autodlApiProfile(
  id: string,
  preset: AutodlPreset,
  providerId = "",
  baseUrl = "https://autodl.art",
): ApiProfile {
  const origin = baseUrl.trim().replace(/\/+$/, "") || "https://autodl.art";
  return {
    ...emptyApiProfile(id, preset.label, "autodl", ["h3"], providerId, origin),
    submitUrl: `${origin}/api/v1/comfyui/comfyui_workflow/${preset.id}`,
    queryUrl: `${origin}/api/v1/comfyui/comfyui_workflow/result/{task_id}`,
    resolutions: formatResolutionsJson(preset.resolutions),
    defaultSeed: preset.defaultSeed,
  };
}

export function qianwenApiProfile(
  id: string,
  preset: QianwenPreset,
  providerId = "",
  baseUrl = "https://maas.qianwenaiapi.com/api/v1",
): ApiProfile {
  const root =
    baseUrl.trim().replace(/\/+$/, "") ||
    "https://maas.qianwenaiapi.com/api/v1";
  return {
    ...emptyApiProfile(
      id,
      preset.label,
      "qianwen",
      [...preset.modelFamilies],
      providerId,
      root,
    ),
    submitUrl: `${root}/services/aigc/video-generation/video-synthesis`,
    queryUrl: `${root}/tasks/{task_id}`,
    resolutions: formatResolutionsJson(preset.resolutions),
    model: preset.model,
    audio: true,
    watermark: false,
    promptExtend: preset.promptExtend,
  };
}

export function xiaoyunqueApiProfile(
  id: string,
  preset: XiaoyunquePreset,
  providerId = "",
  baseUrl = "https://xyq.jianying.com",
): ApiProfile {
  const origin =
    baseUrl.trim().replace(/\/+$/, "") || "https://xyq.jianying.com";
  return {
    ...emptyApiProfile(
      id,
      preset.label,
      "xiaoyunque",
      [...preset.modelFamilies],
      providerId,
      origin,
    ),
    submitUrl: `${origin}/api/biz/v1/skill/submit_run`,
    queryUrl: `${origin}/api/biz/v1/agent/query_generate_video_result`,
    uploadUrl: `${origin}/api/biz/v1/skill/upload_file`,
    resolutions: formatResolutionsJson(preset.resolutions),
    model: preset.model,
  };
}

export interface VideoApiOptions {
  platformType: ApiPlatformType;
  promptDialect: ProjectVideoModel;
  model: string;
  resolutions: string[];
  defaultResolution: string;
  defaultSeed: string;
  maxImages: number;
  maxAudios: number;
  minDuration: number;
  maxDuration: number;
  supportsSeed: boolean;
  supportsAutoDuration: boolean;
  supportsFirstFrameMode: boolean;
  requiresImage: boolean;
}

export const FALLBACK_VIDEO_OPTIONS: VideoApiOptions = {
  platformType: "autodl",
  promptDialect: "h3",
  model: "",
  resolutions: [...AUTODL_RESOLUTION_PRESETS[0].resolutions],
  defaultResolution: "480p横",
  defaultSeed: AUTODL_RESOLUTION_PRESETS[0].defaultSeed,
  maxImages: 9,
  maxAudios: 3,
  minDuration: 1,
  maxDuration: 15,
  supportsSeed: true,
  supportsAutoDuration: false,
  supportsFirstFrameMode: false,
  requiresImage: true,
};

export const FALLBACK_QIANWEN_OPTIONS: VideoApiOptions = {
  platformType: "qianwen",
  promptDialect: "wan",
  model: "happywan",
  resolutions: [...HAPPYWAN_DEFAULT_RESOLUTIONS],
  defaultResolution: "720P横(16:9)",
  defaultSeed: "",
  maxImages: 50,
  maxAudios: 10,
  minDuration: 2,
  maxDuration: 45,
  supportsSeed: false,
  supportsAutoDuration: true,
  supportsFirstFrameMode: true,
  requiresImage: false,
};

export const FALLBACK_XIAOYUNQUE_OPTIONS: VideoApiOptions = {
  platformType: "xiaoyunque",
  promptDialect: "seedance",
  model: "Seedance_2.5",
  resolutions: [...XIAOYUNQUE_DEFAULT_RESOLUTIONS],
  defaultResolution: "720p横(16:9)",
  defaultSeed: "",
  maxImages: 30,
  maxAudios: 10,
  minDuration: 2,
  maxDuration: 30,
  supportsSeed: false,
  supportsAutoDuration: false,
  supportsFirstFrameMode: true,
  requiresImage: false,
};

export function fallbackVideoOptionsForPlatform(
  platform: ApiPlatformType,
  promptDialect?: ProjectVideoModel,
): VideoApiOptions {
  if (platform === "qianwen") {
    return {
      ...FALLBACK_QIANWEN_OPTIONS,
      promptDialect: promptDialect ?? "wan",
    };
  }
  if (platform === "xiaoyunque") {
    return {
      ...FALLBACK_XIAOYUNQUE_OPTIONS,
      promptDialect: promptDialect ?? "seedance",
    };
  }
  return {
    ...FALLBACK_VIDEO_OPTIONS,
    promptDialect: promptDialect ?? "h3",
  };
}

export function fallbackVideoOptionsForModel(
  modelFamily: ProjectVideoModel,
): VideoApiOptions {
  if (modelFamily === "wan") return FALLBACK_QIANWEN_OPTIONS;
  if (modelFamily === "seedance") return FALLBACK_XIAOYUNQUE_OPTIONS;
  return FALLBACK_VIDEO_OPTIONS;
}

export function detectAutodlPreset(
  profile: Pick<ApiProfile, "name" | "submitUrl">,
) {
  const text = `${profile.name} ${profile.submitUrl}`;
  return (
    AUTODL_RESOLUTION_PRESETS.find((preset) => text.includes(preset.id)) ?? null
  );
}

export function autodlPresetValues(
  profile: Pick<
    ApiProfile,
    "name" | "submitUrl" | "type" | "resolutions" | "defaultSeed"
  >,
): Partial<Pick<ApiProfile, "resolutions" | "defaultSeed">> | null {
  if (profile.type !== "autodl") return null;
  const preset = detectAutodlPreset(profile);
  if (!preset) return null;
  const updates: Partial<Pick<ApiProfile, "resolutions" | "defaultSeed">> = {};
  if (!profile.resolutions.trim()) {
    updates.resolutions = formatResolutionsJson(preset.resolutions);
  }
  if (!profile.defaultSeed.trim()) {
    updates.defaultSeed = preset.defaultSeed;
  }
  return Object.keys(updates).length ? updates : null;
}

export function fillEmptyAutodlPreset(profile: ApiProfile): ApiProfile {
  const preset = autodlPresetValues(profile);
  return preset ? { ...profile, ...preset } : profile;
}

export function emptyPlatformAccount(
  id: string,
  platform: ApiPlatformType = "autodl",
  billingMode?: string,
): PlatformAccount {
  const preset =
    PLATFORM_ENDPOINT_PRESETS[platform].find(
      (item) => item.billingMode === billingMode,
    ) ?? PLATFORM_ENDPOINT_PRESETS[platform][0];
  const baseName =
    API_PLATFORM_TYPES.find((item) => item.id === platform)?.label ?? platform;
  return {
    id,
    name:
      platform === "qianwen" && preset.billingMode === "token_plan"
        ? "千问 Token Plan"
        : platform === "qianwen"
          ? "千问按量付费"
          : baseName,
    platform,
    billingMode: preset.billingMode,
    baseUrl: preset.baseUrl,
    hasAuthorization: false,
    keyExpiresAt: "",
  };
}

export function emptyApiProfile(
  id: string,
  name: string,
  type: ApiPlatformType = "autodl",
  modelFamilies?: ProjectVideoModel[],
  providerId = "",
  baseUrl = "",
): Omit<ApiProfile, "hasAuthorization"> & { hasAuthorization: false } {
  const root =
    baseUrl.trim().replace(/\/+$/, "") ||
    PLATFORM_ENDPOINT_PRESETS[type][0].baseUrl;
  if (type === "qianwen") {
    return {
      id,
      name,
      type: "qianwen",
      providerId,
      modelFamilies: modelFamilies?.length ? [...modelFamilies] : ["wan"],
      submitUrl: `${root}/services/aigc/video-generation/video-synthesis`,
      queryUrl: `${root}/tasks/{task_id}`,
      uploadUrl: "",
      resolutions: formatResolutionsJson(HAPPYWAN_DEFAULT_RESOLUTIONS),
      defaultSeed: "",
      model: "happywan",
      audio: true,
      watermark: false,
      promptExtend: false,
      hasAuthorization: false,
    };
  }
  if (type === "xiaoyunque") {
    const model =
      modelFamilies?.[0] === "h3"
        ? "MiniMax-H3"
        : modelFamilies?.[0] === "wan"
          ? "wan3.0"
          : "Seedance_2.5";
    return {
      id,
      name,
      type: "xiaoyunque",
      providerId,
      modelFamilies: modelFamilies?.length
        ? [...modelFamilies]
        : inferDefaultFamiliesForProfile("xiaoyunque", model),
      submitUrl: `${root}/api/biz/v1/skill/submit_run`,
      queryUrl: `${root}/api/biz/v1/agent/query_generate_video_result`,
      uploadUrl: `${root}/api/biz/v1/skill/upload_file`,
      resolutions: formatResolutionsJson(XIAOYUNQUE_DEFAULT_RESOLUTIONS),
      defaultSeed: "",
      model,
      audio: true,
      watermark: false,
      promptExtend: false,
      hasAuthorization: false,
    };
  }
  return {
    id,
    name,
    type: "autodl",
    providerId,
    modelFamilies: modelFamilies?.length ? [...modelFamilies] : ["h3"],
    submitUrl: "",
    queryUrl: `${root}/api/v1/comfyui/comfyui_workflow/result/{task_id}`,
    uploadUrl: "",
    resolutions: "",
    defaultSeed: "",
    model: "",
    audio: true,
    watermark: false,
    promptExtend: false,
    hasAuthorization: false,
  };
}

export function routeSupportsModel(
  profile: Pick<ApiProfile, "modelFamilies" | "type" | "model" | "modality">,
  modelFamily: ProjectVideoModel,
): boolean {
  if (profile.modality === "audio") return false;
  const families = profile.modelFamilies?.length
    ? profile.modelFamilies
    : inferDefaultFamiliesForProfile(profile.type || "autodl", profile.model);
  return families.some((family) => family.toLowerCase() === modelFamily);
}

export function routesForModel(
  settings: Pick<GenerationSettings, "profiles">,
  modelFamily: ProjectVideoModel,
): ApiProfile[] {
  return settings.profiles.filter((profile) =>
    routeSupportsModel(profile, modelFamily),
  );
}

export function activeRouteIdForModel(
  settings: Pick<
    GenerationSettings,
    "profiles" | "activeProfileId" | "activeProfileIds"
  >,
  modelFamily: ProjectVideoModel,
): string {
  const matching = routesForModel(settings, modelFamily);
  const mapped = settings.activeProfileIds?.[modelFamily];
  if (mapped && matching.some((profile) => profile.id === mapped)) {
    return mapped;
  }
  if (matching.some((profile) => profile.id === settings.activeProfileId)) {
    return settings.activeProfileId;
  }
  return matching[0]?.id ?? "";
}

export function isRouteReady(profile: ApiProfile): boolean {
  if (
    !profile.hasAuthorization ||
    !profile.submitUrl.trim() ||
    !profile.queryUrl.trim() ||
    tryParseResolutionsJson(profile.resolutions).length === 0
  ) {
    return false;
  }
  if (profile.type === "qianwen") {
    return Boolean(profile.model?.trim());
  }
  if (profile.type === "xiaoyunque") {
    return Boolean(profile.model?.trim() && profile.uploadUrl?.trim());
  }
  return true;
}

export function isXiaoyunqueSeedance20(
  options: Pick<VideoApiOptions, "platformType" | "model">,
): boolean {
  return (
    options.platformType === "xiaoyunque" &&
    [
      "seedance2.0_vision",
      "seedance2.0_fast_vision",
      "seedance_2.0_mini",
      "seedance_2.0_mini_lite",
    ].includes(options.model.trim().toLowerCase())
  );
}

export function optionsFromProfile(
  profile: ApiProfile | undefined,
  promptDialect: ProjectVideoModel = "h3",
): VideoApiOptions {
  if (!profile) return fallbackVideoOptionsForModel(promptDialect);
  const platformType: ApiPlatformType =
    profile.type === "qianwen"
      ? "qianwen"
      : profile.type === "xiaoyunque"
        ? "xiaoyunque"
        : "autodl";
  const resolutions = tryParseResolutionsJson(profile.resolutions);
  const model = (profile.model ?? "").trim();
  const lowerModel = model.toLowerCase();

  if (platformType === "qianwen") {
    const isWan30 = lowerModel.startsWith("wan3.0");
    return {
      platformType: "qianwen",
      promptDialect,
      model,
      resolutions,
      defaultResolution:
        resolutions.find((item) => item === "720P横(16:9)") ??
        resolutions[0] ??
        FALLBACK_QIANWEN_OPTIONS.defaultResolution,
      defaultSeed: "",
      maxImages: isWan30 ? 10 : 50,
      maxAudios: isWan30 ? 5 : 10,
      minDuration: 2,
      maxDuration: isWan30 ? 30 : 45,
      supportsSeed: false,
      supportsAutoDuration: true,
      supportsFirstFrameMode: true,
      requiresImage: false,
    };
  }

  if (platformType === "xiaoyunque") {
    const isSeedance25 = lowerModel === "seedance_2.5";
    const isSeedance20 = isXiaoyunqueSeedance20({ platformType, model });
    const isWan30 = lowerModel.startsWith("wan3.0");
    return {
      platformType: "xiaoyunque",
      promptDialect,
      model,
      resolutions,
      defaultResolution:
        resolutions.find((item) => item === "720p横(16:9)") ??
        resolutions[0] ??
        FALLBACK_XIAOYUNQUE_OPTIONS.defaultResolution,
      defaultSeed: "",
      maxImages: isSeedance25 ? 30 : isSeedance20 ? 9 : Infinity,
      maxAudios: isSeedance25 ? 10 : isSeedance20 ? 3 : Infinity,
      minDuration: 2,
      maxDuration: isSeedance25 || isWan30 ? 30 : 15,
      supportsSeed: false,
      supportsAutoDuration: false,
      supportsFirstFrameMode: true,
      requiresImage: false,
    };
  }

  return {
    platformType: "autodl",
    promptDialect,
    model: "",
    resolutions,
    defaultResolution:
      resolutions[0] ?? FALLBACK_VIDEO_OPTIONS.defaultResolution,
    defaultSeed: profile.defaultSeed.trim(),
    maxImages: 9,
    maxAudios: 3,
    minDuration: 1,
    maxDuration: 15,
    supportsSeed: true,
    supportsAutoDuration: false,
    supportsFirstFrameMode: false,
    requiresImage: true,
  };
}

/** 兼容旧配置：将 v1 profile 补全为 v2 字段并清理字段格式 */
export function migrateApiProfile(raw: Record<string, unknown>): ApiProfile {
  const id = String(raw.id ?? "");
  const name = String(raw.name ?? "");
  const rawType = String(raw.type ?? "autodl").trim().toLowerCase();
  const type: ApiPlatformType =
    rawType === "qianwen"
      ? "qianwen"
      : rawType === "xiaoyunque"
        ? "xiaoyunque"
        : "autodl";
  const providerId = String(raw.providerId ?? "").trim();
  const rawFamilies = Array.isArray(raw.modelFamilies)
    ? (raw.modelFamilies as unknown[])
        .map((item) => String(item).trim().toLowerCase())
        .filter(
          (item): item is ProjectVideoModel =>
            item === "h3" || item === "wan" || item === "seedance",
        )
    : [];
  const submitUrl = String(raw.submitUrl ?? raw.baseUrl ?? "").trim();
  let queryUrl = String(raw.queryUrl ?? "").trim();
  const uploadUrl = String(raw.uploadUrl ?? "").trim();
  let resolutions = String(raw.resolutions ?? "");
  let defaultSeed = String(raw.defaultSeed ?? "");
  const model = String(raw.model ?? "").trim();
  const modelFamilies = [...new Set(rawFamilies)];
  const modality: "video" | "audio" =
    String(raw.modality ?? "video").trim().toLowerCase() === "audio"
      ? "audio"
      : "video";
  const notes = typeof raw.notes === "string" ? raw.notes : "";
  const tags = Array.isArray(raw.tags)
    ? (raw.tags as unknown[]).map((t) => String(t).trim()).filter(Boolean)
    : [];

  if (modality === "audio") {
    return {
      id,
      name,
      type,
      modality: "audio",
      providerId,
      modelFamilies: [],
      submitUrl,
      queryUrl,
      uploadUrl: "",
      resolutions: "",
      defaultSeed: "",
      model,
      audio: true,
      watermark: false,
      promptExtend: false,
      hasAuthorization: Boolean(raw.hasAuthorization),
      notes,
      tags,
    };
  }

  if (type === "autodl") {
    if (!queryUrl && submitUrl) {
      try {
        const url = new URL(submitUrl);
        queryUrl = `${url.origin}/api/v1/comfyui/comfyui_workflow/result/{task_id}`;
      } catch {
        /* ignore */
      }
    }
    if (!resolutions.trim() && submitUrl) {
      const preset =
        detectAutodlPreset({ name: "", submitUrl }) ??
        AUTODL_RESOLUTION_PRESETS[0];
      resolutions = formatResolutionsJson(preset.resolutions);
      if (!defaultSeed) defaultSeed = preset.defaultSeed;
    }
    return {
      id,
      name,
      type: "autodl",
      providerId,
      modelFamilies,
      submitUrl,
      queryUrl,
      uploadUrl: "",
      resolutions,
      defaultSeed,
      model: "",
      audio: true,
      watermark: false,
      promptExtend: false,
      hasAuthorization: Boolean(raw.hasAuthorization),
      notes,
      tags,
    };
  }
  if (type === "xiaoyunque") {
    return {
      id,
      name,
      type: "xiaoyunque",
      providerId,
      modelFamilies,
      submitUrl,
      queryUrl,
      uploadUrl,
      resolutions,
      defaultSeed: "",
      model: model || "Seedance_2.5",
      audio: true,
      watermark: false,
      promptExtend: false,
      hasAuthorization: Boolean(raw.hasAuthorization),
      notes,
      tags,
    };
  }
  return {
    id,
    name,
    type: "qianwen",
    providerId,
    modelFamilies,
    submitUrl,
    queryUrl,
    uploadUrl: "",
    resolutions,
    defaultSeed: "",
    model: model || "happywan",
    audio: raw.audio === undefined ? true : Boolean(raw.audio),
    watermark: Boolean(raw.watermark),
    promptExtend: Boolean(raw.promptExtend),
    hasAuthorization: Boolean(raw.hasAuthorization),
    notes,
    tags,
  };
}

export function migratePlatformAccount(
  raw: Record<string, unknown>,
): PlatformAccount {
  const rawPlatform = String(raw.platform ?? "autodl").trim().toLowerCase();
  const platform: ApiPlatformType =
    rawPlatform === "qianwen"
      ? "qianwen"
      : rawPlatform === "xiaoyunque"
        ? "xiaoyunque"
        : "autodl";
  return {
    id: String(raw.id ?? ""),
    name: String(raw.name ?? ""),
    platform,
    billingMode: String(raw.billingMode ?? "").trim().toLowerCase(),
    baseUrl:
      String(raw.baseUrl ?? "").trim().replace(/\/+$/, "") ||
      PLATFORM_ENDPOINT_PRESETS[platform][0].baseUrl,
    hasAuthorization: Boolean(raw.hasAuthorization),
    keyExpiresAt: String(raw.keyExpiresAt ?? "").trim(),
  };
}

export function migrateGenerationPolicy(raw: unknown): GenerationPolicy {
  const data = (raw ?? {}) as Partial<GenerationPolicy>;
  const clamp = (value: unknown, fallback: number, min: number, max: number) => {
    const n = typeof value === "number" ? value : Number(value);
    return Number.isFinite(n) ? Math.min(max, Math.max(min, Math.round(n))) : fallback;
  };
  return {
    primaryRouteId:
      typeof data.primaryRouteId === "string" ? data.primaryRouteId.trim() : "",
    fallbackRouteIds: Array.isArray(data.fallbackRouteIds)
      ? data.fallbackRouteIds
          .map((item) => String(item).trim())
          .filter(Boolean)
      : [],
    defaultAudioRouteId:
      typeof data.defaultAudioRouteId === "string"
        ? data.defaultAudioRouteId.trim()
        : "",
    draftResolution:
      typeof data.draftResolution === "string" && data.draftResolution.trim()
        ? data.draftResolution.trim()
        : DEFAULT_GENERATION_POLICY.draftResolution,
    finalResolution:
      typeof data.finalResolution === "string" && data.finalResolution.trim()
        ? data.finalResolution.trim()
        : DEFAULT_GENERATION_POLICY.finalResolution,
    maxDraftAttempts: clamp(
      data.maxDraftAttempts,
      DEFAULT_GENERATION_POLICY.maxDraftAttempts,
      1,
      50,
    ),
    maxFinalAttempts: clamp(
      data.maxFinalAttempts,
      DEFAULT_GENERATION_POLICY.maxFinalAttempts,
      1,
      50,
    ),
    maxEpisodeJobs: clamp(
      data.maxEpisodeJobs,
      DEFAULT_GENERATION_POLICY.maxEpisodeJobs,
      1,
      1000,
    ),
    requireScriptApproval:
      data.requireScriptApproval === undefined
        ? false
        : Boolean(data.requireScriptApproval),
    requireUpscaleApproval:
      data.requireUpscaleApproval === undefined
        ? false
        : Boolean(data.requireUpscaleApproval),
  };
}

export function migrateGenerationSettings(raw: unknown): GenerationSettings {
  const data = (raw ?? {}) as {
    schemaVersion?: number;
    providers?: Record<string, unknown>[];
    profiles?: Record<string, unknown>[];
    activeProfileId?: string;
    activeProfileIds?: Record<string, string>;
    defaultResolution?: string;
    policy?: unknown;
  };
  const providers = (data.providers ?? []).map(migratePlatformAccount);
  const profiles = (data.profiles ?? []).map(migrateApiProfile);
  const activeProfileIds: Record<string, string> = {};
  if (data.activeProfileIds && typeof data.activeProfileIds === "object") {
    for (const [rawKey, id] of Object.entries(data.activeProfileIds)) {
      if (typeof id !== "string" || !id.trim()) continue;
      const lower = rawKey.toLowerCase();
      const mapped =
        lower === "autodl" ? "h3" : lower === "qianwen" ? "wan" : lower;
      if (mapped === "h3" || mapped === "wan" || mapped === "seedance") {
        activeProfileIds[mapped] = id.trim();
      }
    }
  }
  const active = profiles.find(
    (p) => p.id === data.activeProfileId && p.modality !== "audio",
  );
  if (active) {
    for (const family of active.modelFamilies) {
      if (!activeProfileIds[family]) activeProfileIds[family] = active.id;
    }
  }
  const options = optionsFromProfile(active);
  return {
    schemaVersion: data.schemaVersion ?? 2,
    providers,
    profiles,
    activeProfileId: data.activeProfileId ?? "",
    activeProfileIds,
    defaultResolution:
      data.defaultResolution?.trim() || options.defaultResolution,
    policy: migrateGenerationPolicy(data.policy),
  };
}

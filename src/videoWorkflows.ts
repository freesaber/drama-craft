import type {
  ApiProfile,
  ApiPlatformType,
  GenerationProviderBinding,
  GenerationSettings,
  ProjectVideoModel,
  SupportedVideoModel,
} from "./types";

export const PROJECT_VIDEO_MODELS: {
  id: ProjectVideoModel;
  label: string;
  shortLabel: string;
  description: string;
  supported: boolean;
}[] = [
  {
    id: "h3",
    label: "H3（MiniMax H3 · AutoDL）",
    shortLabel: "H3",
    description: "1—15 秒，支持 1—9 张参考图与 0—3 段参考音频，使用 AutoDL 接口",
    supported: true,
  },
  {
    id: "wan",
    label: "Wan（千问 HappyWan）",
    shortLabel: "Wan",
    description:
      "2—45 秒或智能时长，支持首帧与全模态参考（最多 50 图 / 10 音频），使用千问 AI 平台接口",
    supported: true,
  },
  {
    id: "seedance",
    label: "Seedance（暂不支持）",
    shortLabel: "Seedance",
    description: "当前版本暂未接入 Seedance，创建项目暂不可选",
    supported: false,
  },
];

export function normalizeProjectVideoModel(
  model?: string | null,
): SupportedVideoModel {
  return model?.trim().toLowerCase() === "wan" ? "wan" : "h3";
}

export function platformForProjectModel(
  model?: string | null,
): ApiPlatformType {
  return normalizeProjectVideoModel(model) === "wan" ? "qianwen" : "autodl";
}

export function projectModelLabel(model?: string | null): string {
  const key = (model ?? "h3").trim().toLowerCase();
  if (key === "wan") return "Wan · 千问 HappyWan";
  if (key === "seedance") return "Seedance";
  return "H3 · AutoDL";
}

export function projectModelBadge(model?: string | null): string {
  const key = (model ?? "h3").trim().toLowerCase();
  if (key === "wan") return "Wan";
  if (key === "seedance") return "Seedance";
  return "H3";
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

export function videoApiName(
  submitUrl: string | undefined,
  profile: ApiProfile | undefined,
): string {
  if (!submitUrl) return "";
  const name = profile?.name.trim();
  if (name) return name;
  try {
    const url = new URL(submitUrl);
    return url.pathname.split("/").filter(Boolean).at(-1) ?? url.hostname;
  } catch {
    return "";
  }
}

export const API_PLATFORM_TYPES: { id: ApiPlatformType; label: string }[] = [
  { id: "autodl", label: "AutoDL" },
  { id: "qianwen", label: "千问 HappyWan" },
];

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

export const HAPPYWAN_MODEL_OPTIONS = ["happywan", "happywan-prime"] as const;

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
  if (!Array.isArray(parsed)) throw new Error("resolution 须为 JSON 数组");
  const values = parsed.map((item) => {
    if (typeof item !== "string" || !item.trim())
      throw new Error("resolution 列表每一项须为非空字符串");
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

/** 千问 AI 平台 HappyWan 预设（按量付费与 Token Plan 套餐接口域名与 API Key 须匹配）。 */
export const QIANWEN_PRESETS = [
  {
    id: "happywan_payg",
    label: "happywan（按量付费 · 标准版）",
    model: "happywan",
    submitUrl:
      "https://maas.qianwenaiapi.com/api/v1/services/aigc/video-generation/video-synthesis",
    queryUrl: "https://maas.qianwenaiapi.com/api/v1/tasks/{task_id}",
    resolutions: HAPPYWAN_DEFAULT_RESOLUTIONS,
  },
  {
    id: "happywan_prime_payg",
    label: "happywan-prime（按量付费 · 优速版）",
    model: "happywan-prime",
    submitUrl:
      "https://maas.qianwenaiapi.com/api/v1/services/aigc/video-generation/video-synthesis",
    queryUrl: "https://maas.qianwenaiapi.com/api/v1/tasks/{task_id}",
    resolutions: HAPPYWAN_DEFAULT_RESOLUTIONS,
  },
  {
    id: "happywan_token_plan",
    label: "happywan（Token Plan 套餐）",
    model: "happywan",
    submitUrl:
      "https://token-plan.maas.qianwenaiapi.com/api/v1/services/aigc/video-generation/video-synthesis",
    queryUrl: "https://token-plan.maas.qianwenaiapi.com/api/v1/tasks/{task_id}",
    resolutions: HAPPYWAN_DEFAULT_RESOLUTIONS,
  },
] as const;

export type QianwenPreset = (typeof QIANWEN_PRESETS)[number];

export function autodlApiProfile(id: string, preset: AutodlPreset): ApiProfile {
  return {
    ...emptyApiProfile(id, preset.label, "autodl"),
    submitUrl: `https://autodl.art/api/v1/comfyui/comfyui_workflow/${preset.id}`,
    queryUrl:
      "https://autodl.art/api/v1/comfyui/comfyui_workflow/result/{task_id}",
    resolutions: formatResolutionsJson(preset.resolutions),
    defaultSeed: preset.defaultSeed,
  };
}

export function qianwenApiProfile(
  id: string,
  preset: QianwenPreset,
): ApiProfile {
  return {
    ...emptyApiProfile(id, preset.label, "qianwen"),
    submitUrl: preset.submitUrl,
    queryUrl: preset.queryUrl,
    resolutions: formatResolutionsJson(preset.resolutions),
    model: preset.model,
    audio: true,
    watermark: false,
  };
}

export interface VideoApiOptions {
  platformType: ApiPlatformType;
  resolutions: string[];
  defaultResolution: string;
  defaultSeed: string;
  maxImages: number;
  maxAudios: number;
  minDuration: number;
  maxDuration: number;
  supportsSeed: boolean;
  supportsAutoDuration: boolean;
}

export const FALLBACK_VIDEO_OPTIONS: VideoApiOptions = {
  platformType: "autodl",
  resolutions: [...AUTODL_RESOLUTION_PRESETS[0].resolutions],
  defaultResolution: "480p横",
  defaultSeed: AUTODL_RESOLUTION_PRESETS[0].defaultSeed,
  maxImages: 9,
  maxAudios: 3,
  minDuration: 1,
  maxDuration: 15,
  supportsSeed: true,
  supportsAutoDuration: false,
};

export const FALLBACK_QIANWEN_OPTIONS: VideoApiOptions = {
  platformType: "qianwen",
  resolutions: [...HAPPYWAN_DEFAULT_RESOLUTIONS],
  defaultResolution: "720P横(16:9)",
  defaultSeed: "",
  maxImages: 50,
  maxAudios: 10,
  minDuration: 2,
  maxDuration: 45,
  supportsSeed: false,
  supportsAutoDuration: true,
};

export function fallbackVideoOptionsForPlatform(
  platform: ApiPlatformType,
): VideoApiOptions {
  return platform === "qianwen"
    ? FALLBACK_QIANWEN_OPTIONS
    : FALLBACK_VIDEO_OPTIONS;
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

export function emptyApiProfile(
  id: string,
  name: string,
  type: ApiPlatformType = "autodl",
): Omit<ApiProfile, "hasAuthorization"> & { hasAuthorization: false } {
  if (type === "qianwen") {
    return {
      id,
      name,
      type: "qianwen",
      submitUrl: "",
      queryUrl: "",
      resolutions: formatResolutionsJson(HAPPYWAN_DEFAULT_RESOLUTIONS),
      defaultSeed: "",
      model: "happywan",
      audio: true,
      watermark: false,
      hasAuthorization: false,
    };
  }
  return {
    id,
    name,
    type: "autodl",
    submitUrl: "",
    queryUrl: "",
    resolutions: "",
    defaultSeed: "",
    model: "",
    audio: true,
    watermark: false,
    hasAuthorization: false,
  };
}

export function profilesForPlatform(
  settings: GenerationSettings,
  platform: ApiPlatformType,
): ApiProfile[] {
  return settings.profiles.filter(
    (profile) => (profile.type || "autodl") === platform,
  );
}

export function activeProfileIdForPlatform(
  settings: GenerationSettings,
  platform: ApiPlatformType,
): string {
  const matching = profilesForPlatform(settings, platform);
  const mapped = settings.activeProfileIds?.[platform];
  if (mapped && matching.some((profile) => profile.id === mapped)) {
    return mapped;
  }
  if (matching.some((profile) => profile.id === settings.activeProfileId)) {
    return settings.activeProfileId;
  }
  return matching[0]?.id ?? "";
}

export function optionsFromProfile(
  profile: ApiProfile | undefined,
  fallbackPlatform: ApiPlatformType = "autodl",
): VideoApiOptions {
  if (!profile) return fallbackVideoOptionsForPlatform(fallbackPlatform);
  const platformType: ApiPlatformType =
    profile.type === "qianwen" ? "qianwen" : "autodl";
  const resolutions = tryParseResolutionsJson(profile.resolutions);
  if (platformType === "qianwen") {
    return {
      platformType: "qianwen",
      resolutions,
      defaultResolution:
        resolutions.find((item) => item === "720P横(16:9)") ??
        resolutions[0] ??
        FALLBACK_QIANWEN_OPTIONS.defaultResolution,
      defaultSeed: "",
      maxImages: 50,
      maxAudios: 10,
      minDuration: 2,
      maxDuration: 45,
      supportsSeed: false,
      supportsAutoDuration: true,
    };
  }
  return {
    platformType: "autodl",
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
  };
}

/** 兼容旧配置：AutoDL 仅有 baseUrl 时迁移为 submit/query；保留千问 HappyWan 字段 */
export function migrateApiProfile(raw: Record<string, unknown>): ApiProfile {
  const id = String(raw.id ?? "");
  const name = String(raw.name ?? "");
  const rawType = String(raw.type ?? "autodl").trim().toLowerCase();
  const type: ApiPlatformType = rawType === "qianwen" ? "qianwen" : "autodl";
  const submitUrl = String(raw.submitUrl ?? raw.baseUrl ?? "").trim();
  let queryUrl = String(raw.queryUrl ?? "").trim();
  let resolutions = String(raw.resolutions ?? "");
  let defaultSeed = String(raw.defaultSeed ?? "");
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
      submitUrl,
      queryUrl,
      resolutions,
      defaultSeed,
      model: "",
      audio: true,
      watermark: false,
      hasAuthorization: Boolean(raw.hasAuthorization),
    };
  }
  return {
    id,
    name,
    type: "qianwen",
    submitUrl,
    queryUrl,
    resolutions,
    defaultSeed: "",
    model: String(raw.model ?? "").trim() || "happywan",
    audio: raw.audio === undefined ? true : Boolean(raw.audio),
    watermark: Boolean(raw.watermark),
    hasAuthorization: Boolean(raw.hasAuthorization),
  };
}

export function migrateGenerationSettings(raw: unknown): GenerationSettings {
  const data = (raw ?? {}) as {
    profiles?: Record<string, unknown>[];
    activeProfileId?: string;
    activeProfileIds?: Record<string, string>;
    defaultResolution?: string;
  };
  const profiles = (data.profiles ?? []).map(migrateApiProfile);
  const activeProfileIds: Record<string, string> = {};
  if (data.activeProfileIds && typeof data.activeProfileIds === "object") {
    for (const [platform, id] of Object.entries(data.activeProfileIds)) {
      if (typeof id === "string" && id.trim()) {
        activeProfileIds[platform.toLowerCase()] = id.trim();
      }
    }
  }
  const active = profiles.find((p) => p.id === data.activeProfileId);
  if (active && !activeProfileIds[active.type]) {
    activeProfileIds[active.type] = active.id;
  }
  const options = optionsFromProfile(active);
  return {
    profiles,
    activeProfileId: data.activeProfileId ?? "",
    activeProfileIds,
    defaultResolution:
      data.defaultResolution?.trim() || options.defaultResolution,
  };
}

import type {
  ApiPlatformType,
  EpisodeData,
  ShotCard,
  WanTaskMode,
} from "./types";
import { matchConfiguredResolution } from "./videoWorkflows";

export type InputAsset = { reference: string; label: string };

export interface PreparedGenerationSelection {
  prompt: string;
  imageRefs: string[];
  audioRefs: string[];
}

export interface GenerationPromptIssue {
  tag: string;
  kind: "cancelled-reference" | "missing-reference";
}

export function isValidDurationForPlatform(
  duration: number,
  platformType: ApiPlatformType = "autodl",
): boolean {
  if (!Number.isInteger(duration)) return false;
  if (platformType === "qianwen") {
    return duration === -1 || (duration >= 2 && duration <= 45);
  }
  return duration >= 1 && duration <= 15;
}

export function inferWanTaskMode(
  card: ShotCard,
  imageCount: number,
  audioCount: number,
): WanTaskMode {
  if (imageCount === 1 && audioCount === 0) {
    if (card.videoInputs.some((item) => /^first_frame$/i.test(item.param))) {
      return "first_frame";
    }
    if (
      card.videoInputs.some((item) =>
        /^reference_image(?:_\d+)?$/i.test(item.param),
      )
    ) {
      return "reference";
    }
    if (/@图片?\s*1(?![0-9])/.test(card.fields.videoPrompt.value)) {
      return "reference";
    }
    return "first_frame";
  }
  return "reference";
}

export function replayGenerationReferences(
  recorded: {
    imageRefs?: string[] | null;
    audioRefs?: string[] | null;
  },
  fallbackImageRefs: string[],
  fallbackAudioRefs: string[],
  platformType: ApiPlatformType = "autodl",
) {
  // For AutoDL, every valid video request has at least one image; an empty list
  // means legacy history written before input references were recorded.
  // For Qianwen HappyWan, text-only generation can have an intentionally empty image list.
  if (
    !Array.isArray(recorded.imageRefs) ||
    (platformType !== "qianwen" && !recorded.imageRefs.length)
  ) {
    return {
      imageRefs: fallbackImageRefs,
      audioRefs: fallbackAudioRefs,
    };
  }
  return {
    imageRefs: recorded.imageRefs,
    audioRefs: Array.isArray(recorded.audioRefs)
      ? recorded.audioRefs
      : fallbackAudioRefs,
  };
}

export function regenerationSelections(
  images: InputAsset[],
  audios: InputAsset[],
  recorded: {
    imageRefs?: string[] | null;
    audioRefs?: string[] | null;
  },
  platformType: ApiPlatformType = "autodl",
) {
  const references = replayGenerationReferences(
    recorded,
    images.map((item) => item.reference),
    audios.map((item) => item.reference),
    platformType,
  );
  const selectedImages = new Set(references.imageRefs);
  const selectedAudios = new Set(references.audioRefs);
  return {
    images: images.map(
      (item, index) =>
        (platformType !== "qianwen" && index === 0) ||
        selectedImages.has(item.reference),
    ),
    audios: audios.map((item) => selectedAudios.has(item.reference)),
  };
}

function sourceSlot(
  item: InputAsset,
  kind: "Picture" | "Audio",
  index: number,
  platformType: ApiPlatformType,
) {
  if (platformType === "qianwen") {
    const pattern =
      kind === "Picture" ? /@?图片?\s*(\d+)/ : /@?音频\s*(\d+)/;
    const match = pattern.exec(item.label);
    return match ? Number(match[1]) : index + 1;
  }
  const match = new RegExp(`${kind}\\s*(\\d+)`, "i").exec(item.label);
  return match ? Number(match[1]) : index + 1;
}

function tagPattern(
  kind: "Picture" | "Audio",
  slot: number,
  flags: string,
  platformType: ApiPlatformType,
) {
  if (platformType === "qianwen") {
    return kind === "Picture"
      ? new RegExp(`@图片?\\s*${slot}(?![0-9])`, flags)
      : new RegExp(`@音频\\s*${slot}(?![0-9])`, flags);
  }
  return new RegExp(`<${kind}\\s*${slot}>`, flags);
}

function formatTag(
  kind: "Picture" | "Audio",
  slot: number,
  platformType: ApiPlatformType,
) {
  if (platformType === "qianwen") {
    return kind === "Picture" ? `@图${slot}` : `@音频${slot}`;
  }
  return `<${kind} ${slot}>`;
}

function cancelledMarker(
  kind: "Picture" | "Audio",
  slot: number,
  platformType: ApiPlatformType,
) {
  if (platformType === "qianwen") {
    return `⟦已取消 ${kind === "Picture" ? "图" : "音频"} ${slot}⟧`;
  }
  return `⟦已取消 ${kind} ${slot}⟧`;
}

function prepareReferences(
  prompt: string,
  items: InputAsset[],
  selected: readonly boolean[],
  kind: "Picture" | "Audio",
  platformType: ApiPlatformType,
) {
  const entries = items.map((item, index) => ({
    item,
    selected: selected[index] !== false,
    oldSlot: sourceSlot(item, kind, index, platformType),
    placeholder: `\uE000${kind}-${index}\uE001`,
  }));
  let nextPrompt = prompt;

  for (const entry of entries.filter((item) => item.selected)) {
    nextPrompt = nextPrompt.replace(
      tagPattern(kind, entry.oldSlot, "gi", platformType),
      entry.placeholder,
    );
  }

  for (const entry of entries.filter((item) => !item.selected)) {
    const declaration =
      platformType === "qianwen"
        ? new RegExp(
            `^[ \\t]*(?:[-*]\\s*)?@(?:${kind === "Picture" ? "图片?" : "音频"})\\s*${entry.oldSlot}(?![0-9])[^\\r\\n]*[：:].*(?:\\r?\\n|$)`,
            "gim",
          )
        : new RegExp(
            `^[ \\t]*<${kind}\\s*${entry.oldSlot}>[ \\t]*[：:].*(?:\\r?\\n|$)`,
            "gim",
          );
    nextPrompt = nextPrompt.replace(declaration, "");
    nextPrompt = nextPrompt.replace(
      tagPattern(kind, entry.oldSlot, "gi", platformType),
      cancelledMarker(kind, entry.oldSlot, platformType),
    );
  }

  const kept = entries.filter((item) => item.selected);
  kept.forEach((entry, index) => {
    nextPrompt = nextPrompt.replaceAll(
      entry.placeholder,
      formatTag(kind, index + 1, platformType),
    );
  });

  return {
    prompt: nextPrompt,
    references: kept.map((entry) => entry.item.reference),
  };
}

export function prepareGenerationSelection(
  prompt: string,
  images: InputAsset[],
  audios: InputAsset[],
  selectedImages: readonly boolean[],
  selectedAudios: readonly boolean[],
  platformType: ApiPlatformType = "autodl",
): PreparedGenerationSelection {
  const imageResult = prepareReferences(
    prompt,
    images,
    selectedImages,
    "Picture",
    platformType,
  );
  const audioResult = prepareReferences(
    imageResult.prompt,
    audios,
    selectedAudios,
    "Audio",
    platformType,
  );
  return {
    prompt: audioResult.prompt.replace(/\n{3,}/g, "\n\n").trim(),
    imageRefs: imageResult.references,
    audioRefs: audioResult.references,
  };
}

export function generationPromptIssues(
  prompt: string,
  imageCount: number,
  audioCount: number,
  platformType: ApiPlatformType = "autodl",
): GenerationPromptIssue[] {
  const issues: GenerationPromptIssue[] = [];
  const seen = new Set<string>();
  if (platformType === "qianwen") {
    for (const match of prompt.matchAll(/⟦已取消 (图|音频) (\d+)⟧/g)) {
      const tag = `@${match[1]}${match[2]}`;
      const key = `cancelled:${tag}`;
      if (!seen.has(key)) {
        seen.add(key);
        issues.push({ tag, kind: "cancelled-reference" });
      }
    }
    for (const match of prompt.matchAll(/@(图片?|音频)\s*(\d+)(?![0-9])/g)) {
      const isImage = match[1].startsWith("图");
      const slot = Number(match[2]);
      const count = isImage ? imageCount : audioCount;
      if (slot >= 1 && slot <= count) continue;
      const tag = isImage ? `@图${slot}` : `@音频${slot}`;
      const key = `missing:${tag}`;
      if (!seen.has(key)) {
        seen.add(key);
        issues.push({ tag, kind: "missing-reference" });
      }
    }
    return issues;
  }
  for (const match of prompt.matchAll(/⟦已取消 (Picture|Audio) (\d+)⟧/g)) {
    const tag = `<${match[1]} ${match[2]}>`;
    const key = `cancelled:${tag}`;
    if (!seen.has(key)) {
      seen.add(key);
      issues.push({ tag, kind: "cancelled-reference" });
    }
  }
  for (const match of prompt.matchAll(/<(Picture|Audio)\s*(\d+)>/gi)) {
    const kind = /^picture$/i.test(match[1]) ? "Picture" : "Audio";
    const slot = Number(match[2]);
    const count = kind === "Picture" ? imageCount : audioCount;
    if (slot >= 1 && slot <= count) continue;
    const tag = `<${kind} ${slot}>`;
    const key = `missing:${tag}`;
    if (!seen.has(key)) {
      seen.add(key);
      issues.push({ tag, kind: "missing-reference" });
    }
  }
  return issues;
}

export function mediaKind(
  reference: string,
): "image" | "audio" | "video" | null {
  const clean = reference.split(/[?#]/)[0].toLowerCase();
  if (/\.(png|jpe?g|webp|bmp|gif)$/.test(clean)) return "image";
  if (/\.(mp3|wav|flac)$/.test(clean)) return "audio";
  if (/\.mp4$/.test(clean)) return "video";
  return null;
}

function unique(items: InputAsset[]) {
  const seen = new Set<string>();
  return items.filter((item) => {
    if (!item.reference || seen.has(item.reference)) return false;
    seen.add(item.reference);
    return true;
  });
}

export function shotImageInputs(
  card: ShotCard,
  episode: EpisodeData,
  maxImages = 9,
  platformType: ApiPlatformType = "autodl",
): InputAsset[] {
  if (card.videoInputs.length)
    return card.videoInputs
      .filter((item) => item.kind === "image")
      .slice(0, maxImages)
      .map((item, index) => {
        if (platformType === "qianwen") {
          const wanMatch = /@?图片?\s*(\d+)/.exec(item.tag);
          return {
            reference: item.reference,
            label: wanMatch ? `@图${wanMatch[1]}` : item.tag || `@图${index + 1}`,
          };
        }
        return {
          reference: item.reference,
          label:
            /Picture\s*\d+/i.exec(item.tag)?.[0]?.replace(/\s+/g, " ") ??
            item.param,
        };
      });
  const cast = new Set(episode.castByShot[card.id] ?? []);
  const items: InputAsset[] = [];
  const frame = card.fields.frameFile.value.trim();
  if (frame) items.push({ reference: frame, label: "首帧" });
  for (const role of episode.characters)
    if (cast.has(role.id) && role.image)
      items.push({ reference: role.image, label: role.name });
  for (const entry of card.references)
    if (mediaKind(entry.reference) === "image")
      items.push({
        reference: entry.reference,
        label: "素材",
      });
  return unique(items).slice(0, maxImages);
}

export function shotAudioInputs(
  card: ShotCard,
  episode: EpisodeData,
  maxAudios = 3,
  platformType: ApiPlatformType = "autodl",
): InputAsset[] {
  if (card.videoInputs.length)
    return card.videoInputs
      .filter((item) => item.kind === "audio")
      .slice(0, maxAudios)
      .map((item, index) => {
        if (platformType === "qianwen") {
          const wanMatch = /@?音频\s*(\d+)/.exec(item.tag);
          return {
            reference: item.reference,
            label: wanMatch
              ? `@音频${wanMatch[1]}`
              : item.tag || `@音频${index + 1}`,
          };
        }
        return {
          reference: item.reference,
          label:
            /Audio\s*\d+/i.exec(item.tag)?.[0]?.replace(/\s+/g, " ") ??
            item.param,
        };
      });
  const cast = new Set(episode.castByShot[card.id] ?? []);
  const items: InputAsset[] = [];
  for (const role of episode.characters)
    if (cast.has(role.id) && role.voice)
      items.push({ reference: role.voice, label: role.name });
  for (const entry of card.references)
    if (mediaKind(entry.reference) === "audio")
      items.push({
        reference: entry.reference,
        label: "声音",
      });
  return unique(items).slice(0, maxAudios);
}

/** Planned `视频文件名` is always filled in v1 episodes; only an on-disk file counts. */
export function hasSelectedVideo(
  card: ShotCard,
  videoExists: boolean,
): boolean {
  return Boolean(card.fields.videoFile.value.trim()) && videoExists;
}

export function shotGenerationPayload(
  card: ShotCard,
  episode: EpisodeData,
  options: {
    platformType?: ApiPlatformType;
    maxImages?: number;
    maxAudios?: number;
    defaultResolution?: string;
    resolutions?: readonly string[];
    defaultSeed?: string;
  } = {},
): {
  shotId: string;
  shotTitle: string;
  prompt: string;
  duration: number;
  resolution: string;
  seed: number | null;
  imageRefs: string[];
  audioRefs: string[];
  taskMode?: WanTaskMode;
} | null {
  const platformType = options.platformType ?? "autodl";
  const prompt = card.fields.videoPrompt.value.trim();
  const images = shotImageInputs(
    card,
    episode,
    options.maxImages ?? (platformType === "qianwen" ? 50 : 9),
    platformType,
  );
  const audios = shotAudioInputs(
    card,
    episode,
    options.maxAudios ?? (platformType === "qianwen" ? 10 : 3),
    platformType,
  );
  const duration = Number(card.fields.duration.value || "5");
  const resolution = matchConfiguredResolution(
    card.fields.resolution.value,
    options.resolutions ?? [],
    options.defaultResolution ||
      (platformType === "qianwen" ? "720P横(16:9)" : "480p横(864*480)"),
  );
  if (!prompt) return null;
  if (platformType !== "qianwen" && !images.length) return null;
  if (!isValidDurationForPlatform(duration, platformType)) return null;
  return {
    shotId: card.id,
    shotTitle: card.title,
    prompt,
    duration,
    resolution,
    seed:
      platformType === "qianwen"
        ? null
        : options.defaultSeed?.trim()
          ? Number(options.defaultSeed)
          : null,
    imageRefs: images.map((item) => item.reference),
    audioRefs: audios.map((item) => item.reference),
    taskMode:
      platformType === "qianwen"
        ? inferWanTaskMode(card, images.length, audios.length)
        : undefined,
  };
}

import type { AssetEntry, SharedAssetFile } from "./types";

export interface SharedAssetCardItem {
  key: string;
  file: SharedAssetFile;
  category: string;
  entry?: AssetEntry;
  voiceRef?: string;
  thumbnail?: string;
  isCharacter: boolean;
}

function normalizeRelPath(raw: string): string {
  return raw.trim().replaceAll("\\", "/").replace(/^\.\//, "");
}

function fileStem(pathOrName: string): string {
  const base = pathOrName.replace(/.*[/\\]/, "").trim();
  const dot = base.lastIndexOf(".");
  return (dot > 0 ? base.slice(0, dot) : base).trim().toLocaleLowerCase();
}

export function groupSharedAssets(
  files: SharedAssetFile[],
  entries: AssetEntry[],
): SharedAssetCardItem[] {
  const fileByPath = new Map<string, SharedAssetFile>();
  for (const f of files) {
    fileByPath.set(normalizeRelPath(f.relativePath), f);
  }

  const entryByFile = new Map<string, AssetEntry>();
  const entryByName = new Map<string, AssetEntry[]>();
  const consumedThumbnails = new Set<string>();
  const consumedVoices = new Set<string>();

  for (const entry of entries) {
    const normFile = normalizeRelPath(entry.file);
    if (normFile && !entryByFile.has(normFile)) {
      entryByFile.set(normFile, entry);
    }
    const nameKey = entry.name.trim().toLocaleLowerCase();
    if (nameKey) {
      const list = entryByName.get(nameKey) ?? [];
      list.push(entry);
      entryByName.set(nameKey, list);
    }
    if (entry.thumbnail) {
      const normThumb = normalizeRelPath(entry.thumbnail);
      if (fileByPath.has(normThumb)) consumedThumbnails.add(normThumb);
    }
    if (entry.voice?.refPath) {
      const normVoice = normalizeRelPath(entry.voice.refPath);
      if (fileByPath.has(normVoice)) consumedVoices.add(normVoice);
    }
  }

  // Fallback: match `<name>.thumb.png` or `<name>.png` next to a 3D file, and stem-match character voices.
  const unconsumedVoiceByStem = new Map<string, SharedAssetFile[]>();
  for (const f of files) {
    if (f.category === "音色" && f.kind === "audio") {
      const norm = normalizeRelPath(f.relativePath);
      if (consumedVoices.has(norm)) continue;
      const stem = fileStem(f.name);
      if (!stem) continue;
      const list = unconsumedVoiceByStem.get(stem) ?? [];
      list.push(f);
      unconsumedVoiceByStem.set(stem, list);
    }
  }

  // Pass 1: pair unique stem voices to character assets regardless of input ordering.
  const autoVoiceByModelPath = new Map<string, string>();
  for (const f of files) {
    const norm = normalizeRelPath(f.relativePath);
    let entry = entryByFile.get(norm);
    if (!entry) {
      const matches = entryByName.get(fileStem(f.name)) ?? [];
      if (matches.length === 1) entry = matches[0];
    }
    const isCharacter = f.category === "角色" || entry?.type === "character";
    if (!isCharacter || entry?.voice?.refPath?.trim()) continue;
    const stemMatches = unconsumedVoiceByStem.get(fileStem(f.name)) ?? [];
    if (stemMatches.length === 1) {
      const voiceNorm = normalizeRelPath(stemMatches[0].relativePath);
      autoVoiceByModelPath.set(norm, voiceNorm);
      consumedVoices.add(voiceNorm);
    }
  }

  const items: SharedAssetCardItem[] = [];
  for (const f of files) {
    const norm = normalizeRelPath(f.relativePath);
    if (f.category === "音色" && consumedVoices.has(norm)) continue;
    if (consumedThumbnails.has(norm)) continue;
    if (f.kind === "image" && /\.thumb\./i.test(f.name)) {
      // Hide standalone auto-named sidecar thumbnails when paired with a sibling 3D file.
      const baseStem = f.name.replace(/\.thumb\.[^.]+$/i, "").toLocaleLowerCase();
      const hasSibling = files.some(
        (other) =>
          other.relativePath !== f.relativePath &&
          other.category === f.category &&
          (other.kind === "model" || other.kind === "motion") &&
          fileStem(other.name) === baseStem,
      );
      if (hasSibling) continue;
    }

    let entry = entryByFile.get(norm);
    if (!entry) {
      const matches = entryByName.get(fileStem(f.name)) ?? [];
      if (matches.length === 1) entry = matches[0];
    }

    const isCharacter = f.category === "角色" || entry?.type === "character";
    const voiceRef = entry?.voice?.refPath?.trim()
      ? normalizeRelPath(entry.voice.refPath)
      : autoVoiceByModelPath.get(norm);

    let thumbnail = entry?.thumbnail?.trim()
      ? normalizeRelPath(entry.thumbnail)
      : undefined;
    if (!thumbnail && (f.kind === "model" || f.kind === "motion")) {
      const targetStem = fileStem(f.name);
      const sibling = files.find(
        (other) =>
          other.category === f.category &&
          other.kind === "image" &&
          other.name.replace(/\.thumb\.[^.]+$/i, "").toLocaleLowerCase() === targetStem,
      );
      if (sibling) thumbnail = normalizeRelPath(sibling.relativePath);
    }

    items.push({
      key: f.relativePath,
      file: f,
      category: f.category,
      entry,
      voiceRef,
      thumbnail,
      isCharacter,
    });
  }

  return items;
}

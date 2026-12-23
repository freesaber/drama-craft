import type { AssetEntry, SharedAssetFile } from "./types";

export interface SingleViewFiles {
  front?: SharedAssetFile;
  side?: SharedAssetFile;
  back?: SharedAssetFile;
}

export interface SharedAssetCardItem {
  key: string;
  category: string;
  title: string;
  stem: string;
  entry?: AssetEntry;
  /** Primary file used for sorting / fallback info */
  primaryFile: SharedAssetFile;
  /** 3-view / concept turnaround image file (png/jpg/webp, excluding .thumb.* and single-view crops) */
  turnaroundFile?: SharedAssetFile;
  /** Explicit turnaround path from assets.json (may point to an uncreated file or external) */
  turnaroundRef?: string;
  /** Cropped single-angle views (`<stem>_正面`, `<stem>_侧面`, `<stem>_背面`) */
  singleViews?: SingleViewFiles;
  /** 3D model / motion file (.blend/.glb/.fbx/.obj/.bvh) */
  modelFile?: SharedAssetFile;
  /** Explicit model path from assets.json */
  modelRef?: string;
  /** Optional 3D thumbnail image (e.g. `<name>.thumb.png`) */
  thumbnail?: string;
  /** Bound character voice audio reference */
  voiceRef?: string;
  isCharacter: boolean;
  /** True for characters and props (have 3D model tab) */
  hasDualTabs: boolean;
}

type SingleViewRole = "front" | "side" | "back";

function singleViewRole(name: string): SingleViewRole | null {
  if (/_正面\.[^.]+$/i.test(name)) return "front";
  if (/_侧面\.[^.]+$/i.test(name)) return "side";
  if (/_背面\.[^.]+$/i.test(name)) return "back";
  return null;
}

function normalizeRelPath(raw: string): string {
  return raw.trim().replaceAll("\\", "/").replace(/^\.\//, "");
}

function fileStem(pathOrName: string): string {
  const base = pathOrName.replace(/.*[/\\]/, "").trim();
  const stripped = base
    .replace(/\.thumb(?=\.[^.]+$)/i, "")
    .replace(/(?:_三视图|_正面|_侧面|_背面)(?=\.[^.]+$)/i, "");
  const dot = stripped.lastIndexOf(".");
  return (dot > 0 ? stripped.slice(0, dot) : stripped).trim().toLocaleLowerCase();
}

function displayStem(pathOrName: string): string {
  const base = pathOrName.replace(/.*[/\\]/, "").trim();
  const stripped = base
    .replace(/\.thumb(?=\.[^.]+$)/i, "")
    .replace(/(?:_三视图|_正面|_侧面|_背面)(?=\.[^.]+$)/i, "");
  const dot = stripped.lastIndexOf(".");
  return (dot > 0 ? stripped.slice(0, dot) : stripped).trim();
}

function isThumbImage(file: SharedAssetFile): boolean {
  return file.kind === "image" && /\.thumb\.[^.]+$/i.test(file.name);
}

function isTurnaroundImage(file: SharedAssetFile): boolean {
  return file.kind === "image" && !isThumbImage(file) && singleViewRole(file.name) === null;
}

function is3DFile(file: SharedAssetFile): boolean {
  return file.kind === "model" || file.kind === "motion";
}

export function groupSharedAssets(
  files: SharedAssetFile[],
  entries: AssetEntry[],
): SharedAssetCardItem[] {
  const fileByPath = new Map<string, SharedAssetFile>();
  for (const f of files) {
    fileByPath.set(normalizeRelPath(f.relativePath), f);
  }

  const consumed = new Set<string>();
  const consumedVoices = new Set<string>();

  // Index standalone voice audio files by stem for unique fallback matching.
  const voiceFilesByStem = new Map<string, SharedAssetFile[]>();
  for (const f of files) {
    if (f.category === "音色" && f.kind === "audio") {
      const s = fileStem(f.name);
      if (!s) continue;
      const list = voiceFilesByStem.get(s) ?? [];
      list.push(f);
      voiceFilesByStem.set(s, list);
    }
  }

  // Helper to locate a matching file inside a category by stem.
  const findSibling = (
    category: string,
    stem: string,
    predicate: (f: SharedAssetFile) => boolean,
  ) =>
    files.find(
      (f) =>
        !consumed.has(normalizeRelPath(f.relativePath)) &&
        f.category === category &&
        fileStem(f.name) === stem &&
        predicate(f),
    );

  const items: SharedAssetCardItem[] = [];

  // Pass 1: Build cards for explicit assets.json entries first (handles turnaround-only or both).
  for (const entry of entries) {
    const modelNorm = entry.file?.trim() ? normalizeRelPath(entry.file) : "";
    const turnNorm = entry.turnaround?.trim() ? normalizeRelPath(entry.turnaround) : "";
    const thumbNorm = entry.thumbnail?.trim() ? normalizeRelPath(entry.thumbnail) : "";
    const voiceNorm = entry.voice?.refPath?.trim() ? normalizeRelPath(entry.voice.refPath) : "";

    const category =
      entry.type === "character"
        ? "角色"
        : entry.type === "scene"
          ? "场景"
          : entry.type === "prop"
            ? "道具"
            : entry.type === "motion"
              ? "动作"
              : entry.type === "texture"
                ? "贴图"
                : entry.type === "voice"
                  ? "音色"
                  : "其他";

    const stem = fileStem(entry.name || modelNorm || turnNorm);
    const modelFile =
      (modelNorm ? fileByPath.get(modelNorm) : undefined) ??
      (stem ? findSibling(category, stem, is3DFile) : undefined);
    const turnaroundFile =
      (turnNorm ? fileByPath.get(turnNorm) : undefined) ??
      (stem ? findSibling(category, stem, isTurnaroundImage) : undefined);
    const thumbFile =
      (thumbNorm ? fileByPath.get(thumbNorm) : undefined) ??
      (stem ? findSibling(category, stem, isThumbImage) : undefined);

    const frontFile = stem
      ? findSibling(category, stem, (f) => f.kind === "image" && singleViewRole(f.name) === "front")
      : undefined;
    const sideFile = stem
      ? findSibling(category, stem, (f) => f.kind === "image" && singleViewRole(f.name) === "side")
      : undefined;
    const backFile = stem
      ? findSibling(category, stem, (f) => f.kind === "image" && singleViewRole(f.name) === "back")
      : undefined;
    const singleViews: SingleViewFiles | undefined =
      frontFile || sideFile || backFile
        ? { front: frontFile, side: sideFile, back: backFile }
        : undefined;

    if (modelFile) consumed.add(normalizeRelPath(modelFile.relativePath));
    if (turnaroundFile) consumed.add(normalizeRelPath(turnaroundFile.relativePath));
    if (thumbFile) consumed.add(normalizeRelPath(thumbFile.relativePath));
    if (frontFile) consumed.add(normalizeRelPath(frontFile.relativePath));
    if (sideFile) consumed.add(normalizeRelPath(sideFile.relativePath));
    if (backFile) consumed.add(normalizeRelPath(backFile.relativePath));

    let voiceRef = voiceNorm || undefined;
    if (voiceRef && fileByPath.has(voiceRef)) {
      consumedVoices.add(voiceRef);
      consumed.add(voiceRef);
    } else if (!voiceRef && entry.type === "character" && stem) {
      const matches = (voiceFilesByStem.get(stem) ?? []).filter(
        (vf) => !consumedVoices.has(normalizeRelPath(vf.relativePath)),
      );
      if (matches.length === 1) {
        voiceRef = normalizeRelPath(matches[0].relativePath);
        consumedVoices.add(voiceRef);
        consumed.add(voiceRef);
      }
    }

    const primaryFile =
      modelFile ??
      turnaroundFile ??
      thumbFile ?? {
        name: (modelNorm || turnNorm).replace(/.*[/\\]/, "") || entry.name,
        category,
        relativePath: modelNorm || turnNorm,
        kind: modelNorm ? "model" : "image",
        extension: (modelNorm || turnNorm).split(".").pop()?.toLowerCase() ?? "",
        size: 0,
        modifiedAt: "",
      };

    const isCharacter = entry.type === "character";
    const needs3D = isCharacter || entry.type === "prop";
    items.push({
      key: entry.id || primaryFile.relativePath,
      category,
      title: entry.name || displayStem(primaryFile.name),
      stem: entry.name || displayStem(primaryFile.name),
      entry,
      primaryFile,
      turnaroundFile,
      turnaroundRef: turnNorm || turnaroundFile?.relativePath,
      singleViews,
      modelFile,
      modelRef: modelNorm || modelFile?.relativePath,
      thumbnail: thumbNorm || thumbFile?.relativePath,
      voiceRef,
      isCharacter,
      hasDualTabs: needs3D,
    });
  }

  // Pass 2: Group remaining unindexed files in 角色/道具 by stem (3视图/参考图 + 3D模型 + .thumb).
  // Scenes stay pure visual references (no 3D model tab).
  const groupableCategories = new Set(["角色", "道具"]);
  const groupedKeys = new Map<string, SharedAssetFile[]>();
  const standalone: SharedAssetFile[] = [];

  for (const f of files) {
    const norm = normalizeRelPath(f.relativePath);
    if (consumed.has(norm)) continue;
    if (f.category === "音色") continue;
    if (groupableCategories.has(f.category) && (is3DFile(f) || f.kind === "image")) {
      const s = fileStem(f.name);
      const gk = `${f.category}::${s}`;
      const list = groupedKeys.get(gk) ?? [];
      list.push(f);
      groupedKeys.set(gk, list);
    } else {
      standalone.push(f);
    }
  }

  for (const [gk, list] of groupedKeys.entries()) {
    const category = gk.split("::")[0];
    const modelFile = list.find(is3DFile);
    const turnaroundFile = list.find(isTurnaroundImage);
    const thumbFile = list.find(isThumbImage);
    const frontFile = list.find((f) => f.kind === "image" && singleViewRole(f.name) === "front");
    const sideFile = list.find((f) => f.kind === "image" && singleViewRole(f.name) === "side");
    const backFile = list.find((f) => f.kind === "image" && singleViewRole(f.name) === "back");
    const singleViews: SingleViewFiles | undefined =
      frontFile || sideFile || backFile
        ? { front: frontFile, side: sideFile, back: backFile }
        : undefined;
    const primary = modelFile ?? turnaroundFile ?? frontFile ?? thumbFile ?? list[0];
    const stem = fileStem(primary.name);
    const isCharacter = category === "角色";

    let voiceRef: string | undefined;
    if (isCharacter && stem) {
      const matches = (voiceFilesByStem.get(stem) ?? []).filter(
        (vf) => !consumedVoices.has(normalizeRelPath(vf.relativePath)),
      );
      if (matches.length === 1) {
        voiceRef = normalizeRelPath(matches[0].relativePath);
        consumedVoices.add(voiceRef);
        consumed.add(voiceRef);
      }
    }

    items.push({
      key: primary.relativePath,
      category,
      title: displayStem(primary.name),
      stem: displayStem(primary.name),
      primaryFile: primary,
      turnaroundFile,
      turnaroundRef: turnaroundFile?.relativePath,
      singleViews,
      modelFile,
      modelRef: modelFile?.relativePath,
      thumbnail: thumbFile?.relativePath,
      voiceRef,
      isCharacter,
      hasDualTabs: true,
    });

    // If there are extra unconsumed images in the same stem group, keep them visible.
    for (const extra of list) {
      if (
        extra !== modelFile &&
        extra !== turnaroundFile &&
        extra !== thumbFile &&
        extra !== frontFile &&
        extra !== sideFile &&
        extra !== backFile
      ) {
        standalone.push(extra);
      }
    }
  }

  // Pass 3: Emit remaining standalone files (unconsumed voices, motions, textures, etc.).
  for (const f of standalone) {
    const norm = normalizeRelPath(f.relativePath);
    if (consumed.has(norm)) continue;
    items.push({
      key: f.relativePath,
      category: f.category,
      title: f.name,
      stem: displayStem(f.name),
      primaryFile: f,
      modelFile: is3DFile(f) ? f : undefined,
      modelRef: is3DFile(f) ? f.relativePath : undefined,
      turnaroundFile: f.kind === "image" && !isThumbImage(f) ? f : undefined,
      turnaroundRef: f.kind === "image" && !isThumbImage(f) ? f.relativePath : undefined,
      isCharacter: false,
      hasDualTabs: false,
    });
  }

  return items;
}

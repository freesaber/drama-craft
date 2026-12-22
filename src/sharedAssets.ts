import type { SharedAssetFile } from "./types";

export interface CharacterAssetBinding {
  id?: string;
  name?: string;
  file?: string;
  voice?: string;
}

export interface SharedAssetCardItem {
  key: string;
  file: SharedAssetFile;
  category: string;
  characterId?: string;
  characterName?: string;
  voice?: string;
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

export function parseCharacterAssetBindings(
  raw: string | null,
): CharacterAssetBinding[] {
  if (!raw) return [];
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return [];
  }
  if (
    typeof parsed !== "object" ||
    parsed === null ||
    !Array.isArray((parsed as { assets?: unknown }).assets)
  ) {
    return [];
  }
  const result: CharacterAssetBinding[] = [];
  for (const item of (parsed as { assets: unknown[] }).assets) {
    if (typeof item !== "object" || item === null || Array.isArray(item)) {
      continue;
    }
    const record = item as Record<string, unknown>;
    if (record.type !== "character") continue;
    const file =
      typeof record.file === "string" && record.file.trim()
        ? normalizeRelPath(record.file)
        : undefined;
    const voice =
      typeof record.voice === "string" && record.voice.trim()
        ? normalizeRelPath(record.voice)
        : undefined;
    const id =
      typeof record.id === "string" && record.id.trim()
        ? record.id.trim()
        : undefined;
    const name =
      typeof record.name === "string" && record.name.trim()
        ? record.name.trim()
        : undefined;
    result.push({ id, name, file, voice });
  }
  return result;
}

export function groupSharedAssets(
  assets: SharedAssetFile[],
  bindings: CharacterAssetBinding[],
): SharedAssetCardItem[] {
  const assetByPath = new Map<string, SharedAssetFile>();
  for (const asset of assets) {
    assetByPath.set(normalizeRelPath(asset.relativePath), asset);
  }

  const bindingByFile = new Map<string, CharacterAssetBinding>();
  const bindingByName = new Map<string, CharacterAssetBinding[]>();
  for (const binding of bindings) {
    if (binding.file && !bindingByFile.has(binding.file)) {
      bindingByFile.set(binding.file, binding);
    }
    if (binding.name) {
      const key = binding.name.toLocaleLowerCase();
      const list = bindingByName.get(key) ?? [];
      list.push(binding);
      bindingByName.set(key, list);
    }
  }

  const consumedVoices = new Set<string>();
  const voiceByCharacterPath = new Map<string, string>();
  const metaByCharacterPath = new Map<string, CharacterAssetBinding>();

  // 1) Primary source: explicit bindings from assets.json
  for (const asset of assets) {
    if (asset.category !== "角色") continue;
    const normPath = normalizeRelPath(asset.relativePath);
    let binding = bindingByFile.get(normPath);
    if (!binding) {
      const matches = bindingByName.get(fileStem(asset.name)) ?? [];
      if (matches.length === 1) {
        binding = matches[0];
      }
    }
    if (!binding) continue;
    metaByCharacterPath.set(normPath, binding);
    if (binding.voice) {
      voiceByCharacterPath.set(normPath, binding.voice);
      if (assetByPath.has(binding.voice)) {
        consumedVoices.add(binding.voice);
      }
    }
  }

  // 2) Fallback: unique stem match for character images without an explicit voice
  const unconsumedVoiceByStem = new Map<string, SharedAssetFile[]>();
  for (const asset of assets) {
    if (asset.category !== "音色" || asset.kind !== "audio") continue;
    const normPath = normalizeRelPath(asset.relativePath);
    if (consumedVoices.has(normPath)) continue;
    const stem = fileStem(asset.name);
    if (!stem) continue;
    const list = unconsumedVoiceByStem.get(stem) ?? [];
    list.push(asset);
    unconsumedVoiceByStem.set(stem, list);
  }

  for (const asset of assets) {
    if (asset.category !== "角色" || asset.kind !== "image") continue;
    const normPath = normalizeRelPath(asset.relativePath);
    if (voiceByCharacterPath.has(normPath)) continue;
    const matches = unconsumedVoiceByStem.get(fileStem(asset.name)) ?? [];
    if (matches.length === 1) {
      const voicePath = normalizeRelPath(matches[0].relativePath);
      voiceByCharacterPath.set(normPath, voicePath);
      consumedVoices.add(voicePath);
    }
  }

  const items: SharedAssetCardItem[] = [];
  for (const asset of assets) {
    const normPath = normalizeRelPath(asset.relativePath);
    if (asset.category === "音色" && consumedVoices.has(normPath)) {
      continue;
    }
    const isCharacter = asset.category === "角色";
    const meta = isCharacter ? metaByCharacterPath.get(normPath) : undefined;
    items.push({
      key: asset.relativePath,
      file: asset,
      category: asset.category,
      characterId: meta?.id,
      characterName: meta?.name,
      voice: isCharacter ? voiceByCharacterPath.get(normPath) : undefined,
      isCharacter,
    });
  }

  return items;
}

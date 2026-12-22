import { invoke, isTauri } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import type {
  Candidate,
  DocumentEntry,
  EpisodeDetail,
  EpisodeManifest,
  EpisodeSummary,
  GenerationPolicyOverride,
  GenerationRecord,
  GenerationSettings,
  ManualSubmitPayload,
  Media,
  MergeEpisodeResult,
  ModelCatalog,
  Project,
  ProjectMeta,
  PublicPreferences,
  SharedAssetFile,
  ShotPatch,
  Snapshot,
  SubmitVideoResult,
} from "./types";
import { ui } from "./i18n";

export const desktop = isTauri();

export const api = {
  inspect: (path: string) => invoke<Candidate[]>("inspect_directory", { path }),
  open: (path: string) => invoke<Project>("open_project", { path }),
  close: (handle: string) => invoke<void>("close_project", { handle }),
  create: (
    parent: string,
    name: string,
    characterDirectory?: string,
    voiceDirectory?: string,
  ) =>
    invoke<Project>("create_project", {
      parent,
      name,
      characterDirectory: characterDirectory?.trim() || null,
      voiceDirectory: voiceDirectory?.trim() || null,
    }),
  scan: (handle: string) =>
    invoke<{ documents: DocumentEntry[]; warnings: string[] }>("scan_project", {
      handle,
    }),
  fingerprint: (handle: string) =>
    invoke<string>("project_fingerprint", { handle }),
  sharedAssets: (handle: string) =>
    invoke<SharedAssetFile[]>("list_shared_assets", { handle }),
  updateProjectPolicy: (
    handle: string,
    policy: GenerationPolicyOverride | null,
  ) => invoke<ProjectMeta>("update_project_policy", { handle, policy }),
  read: (handle: string, path: string) =>
    invoke<Snapshot>("read_document", { handle, path }),
  save: (handle: string, path: string, text: string, expectedHash: string) =>
    invoke<Snapshot>("save_document", { handle, path, text, expectedHash }),

  listEpisodes: (handle: string) =>
    invoke<EpisodeSummary[]>("list_episodes", { handle }),
  initEpisode: (handle: string, episodeId: string, title: string) =>
    invoke<EpisodeDetail>("init_episode", { handle, episodeId, title }),
  loadEpisode: (handle: string, episode: string) =>
    invoke<EpisodeDetail>("load_episode", { handle, episode }),
  saveManifest: (handle: string, episode: string, manifest: EpisodeManifest) =>
    invoke<EpisodeManifest>("save_manifest", { handle, episode, manifest }),
  setEpisodeApproval: (
    handle: string,
    episode: string,
    gate: "script" | "upscale",
    approved: boolean,
    note?: string,
  ) =>
    invoke<EpisodeManifest>("set_episode_approval", {
      handle,
      episode,
      gate,
      approved,
      note: note ?? "",
    }),
  upsertShot: (
    handle: string,
    episode: string,
    shotId: string,
    patch: ShotPatch,
  ) => invoke<EpisodeManifest>("upsert_shot", { handle, episode, shotId, patch }),
  deleteShot: (handle: string, episode: string, shotId: string) =>
    invoke<EpisodeManifest>("delete_shot", { handle, episode, shotId }),
  mergeEpisode: (
    handle: string,
    episode: string,
    videos?: string[],
    note?: string,
  ) =>
    invoke<MergeEpisodeResult>("merge_episode_v2", {
      handle,
      episode,
      videos: videos ?? null,
      note: note ?? "",
    }),
  extractContactSheet: (
    handle: string,
    episode: string,
    video: string,
    cols = 3,
    rows = 2,
  ) =>
    invoke<string>("extract_contact_sheet", {
      handle,
      episode,
      video,
      cols,
      rows,
    }),

  media: (handle: string, document: string, reference: string) =>
    invoke<Media>("resolve_media", { handle, document, reference }),
  openMedia: (handle: string, document: string, reference: string) =>
    invoke<void>("open_media", { handle, document, reference }),
  importGenerationMedia: (
    handle: string,
    document: string,
    source: string,
    shotId: string,
    slot: string,
  ) =>
    invoke<string>("import_generation_media", {
      handle,
      document,
      source,
      shotId,
      slot,
    }),
  replaceSharedAsset: (handle: string, source: string, relativePath: string) =>
    invoke<string>("replace_shared_asset", { handle, source, relativePath }),
  copySharedAsset: (handle: string, relativePath: string) =>
    invoke<void>("copy_shared_asset", { handle, relativePath }),
  revealSharedAsset: (handle: string, relativePath: string) =>
    invoke<void>("reveal_shared_asset", { handle, relativePath }),
  replaceProjectMedia: (
    handle: string,
    document: string,
    source: string,
    reference: string,
  ) =>
    invoke<string>("replace_project_media", {
      handle,
      document,
      source,
      reference,
    }),
  copyProjectMedia: (handle: string, document: string, reference: string) =>
    invoke<void>("copy_project_media", { handle, document, reference }),
  copyProjectMediaBatch: (
    handle: string,
    document: string,
    references: string[],
  ) =>
    invoke<number>("copy_project_media_batch", {
      handle,
      document,
      references,
    }),
  revealProjectMedia: (handle: string, document: string, reference: string) =>
    invoke<void>("reveal_project_media", { handle, document, reference }),
  trimMedia: (
    handle: string,
    document: string,
    reference: string,
    start: number,
    end: number,
  ) =>
    invoke<Media>("trim_media", {
      handle,
      document,
      reference,
      start,
      end,
    }),
  exportVideoFrame: (
    handle: string,
    document: string,
    reference: string,
    time: number,
    destination: string,
  ) =>
    invoke<void>("export_video_frame", {
      handle,
      document,
      reference,
      time,
      destination,
    }),
  exportVideoTailFrame: (
    handle: string,
    document: string,
    reference: string,
    end: number,
    destination: string,
  ) =>
    invoke<void>("export_video_tail_frame", {
      handle,
      document,
      reference,
      end,
      destination,
    }),

  preferences: () => invoke<PublicPreferences>("get_preferences"),
  removeRecent: (path: string) =>
    invoke<PublicPreferences>("remove_recent", { path }),
  renameRecent: (path: string, name: string, renameFolder: boolean) =>
    invoke<PublicPreferences>("rename_recent", { path, name, renameFolder }),
  defaultVoiceDirectory: () => invoke<string>("default_voice_directory"),
  cliExecutablePath: () => invoke<string | null>("cli_executable_path"),
  openDirectory: (path: string) => invoke<void>("open_directory", { path }),
  openInTerminal: (path: string) => invoke<void>("open_in_terminal", { path }),

  generationSettings: () =>
    invoke<GenerationSettings>("get_generation_settings"),
  modelCatalog: (handle?: string) =>
    invoke<ModelCatalog>("get_model_catalog", { handle: handle ?? null }),
  generationAuthorization: (providerId: string) =>
    invoke<string>("get_generation_authorization", { providerId }),
  checkProviderBalance: (providerId: string) =>
    invoke<{ balance: string; platform: string }>("check_provider_balance", {
      providerId,
    }),
  setGenerationSettings: (
    configuration: GenerationSettings,
    authorizations: Record<string, string>,
  ) =>
    invoke<GenerationSettings>("set_generation_settings", {
      configuration,
      authorizations,
    }),

  submitGeneration: (handle: string, payload: ManualSubmitPayload) =>
    invoke<SubmitVideoResult>("submit_generation", { handle, payload }),
  pollGeneration: (handle: string, taskId: string) =>
    invoke<GenerationRecord>("poll_generation", { handle, taskId }),
  pollAllActive: (handle: string, episode?: string) =>
    invoke<GenerationRecord[]>("poll_all_active", {
      handle,
      episode: episode ?? null,
    }),
  generationHistory: (handle: string, document: string, shotId: string) =>
    invoke<GenerationRecord[]>("generation_history", {
      handle,
      document,
      shotId,
    }),
  listEpisodeGenerations: (handle: string, episode: string) =>
    invoke<GenerationRecord[]>("list_episode_generations", { handle, episode }),
  listAllGenerations: (handle: string, limit = 200) =>
    invoke<GenerationRecord[]>("list_all_generations", { handle, limit }),
  deleteGeneration: (
    handle: string,
    document: string,
    shotId: string,
    taskId: string,
  ) =>
    invoke<void>("delete_generation", { handle, document, shotId, taskId }),
};

export async function chooseDirectory(): Promise<string | null> {
  if (!desktop) return null;
  const path = await open({
    directory: true,
    multiple: false,
    title: ui.choose,
  });
  return typeof path === "string" ? path : null;
}

export async function chooseMedia(
  kind: "image" | "audio",
): Promise<string | null> {
  if (!desktop) return null;
  const path = await open({
    directory: false,
    multiple: false,
    title: kind === "image" ? "选择参考图片" : "选择参考音频",
    filters: [
      kind === "image"
        ? { name: "图片", extensions: ["jpg", "jpeg", "png", "webp"] }
        : { name: "音频", extensions: ["mp3", "wav", "flac", "mp4"] },
    ],
  });
  return typeof path === "string" ? path : null;
}

export async function chooseFrameExport(
  defaultName: string,
  title = ui.generation.exportFrame,
): Promise<string | null> {
  if (!desktop) return null;
  return save({
    title,
    defaultPath: defaultName,
    filters: [{ name: "PNG", extensions: ["png"] }],
  });
}

export function errorMessage(error: unknown): string {
  if (error && typeof error === "object" && "message" in error)
    return String(error.message);
  return typeof error === "string" ? error : ui.errors.unknown;
}

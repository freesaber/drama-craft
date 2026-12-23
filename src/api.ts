import { invoke, isTauri } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import type {
  ApiConfiguration,
  AssetCatalog,
  AssetEntry,
  BlenderConfig,
  BlenderInfo,
  Candidate,
  DocumentEntry,
  EpisodeDetail,
  EpisodeManifest,
  EpisodeSummary,
  Media,
  MergeEpisodeResult,
  ModelCatalog,
  Project,
  PublicPreferences,
  RenderJobRecord,
  SharedAssetFile,
  ShotPatch,
  Snapshot,
  SubmitRenderRequest,
  SubmitRenderResult,
  TtsJobRecord,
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
  readAssetsCatalog: (handle: string) =>
    invoke<AssetCatalog>("read_assets_catalog", { handle }),
  upsertAsset: (handle: string, entry: AssetEntry) =>
    invoke<AssetCatalog>("upsert_asset", { handle, entry }),
  deleteAsset: (handle: string, assetId: string) =>
    invoke<AssetCatalog>("delete_asset", { handle, assetId }),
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
  upsertShot: (
    handle: string,
    episode: string,
    shotId: string,
    patch: ShotPatch,
  ) =>
    invoke<EpisodeManifest>("upsert_shot", { handle, episode, shotId, patch }),
  deleteShot: (handle: string, episode: string, shotId: string) =>
    invoke<EpisodeManifest>("delete_shot", { handle, episode, shotId }),

  media: (handle: string, document: string, reference: string) =>
    invoke<Media>("resolve_media", { handle, document, reference }),
  openMedia: (handle: string, document: string, reference: string) =>
    invoke<void>("open_media", { handle, document, reference }),
  replaceSharedAsset: (handle: string, source: string, relativePath: string) =>
    invoke<string>("replace_shared_asset", { handle, source, relativePath }),
  copySharedAsset: (handle: string, relativePath: string) =>
    invoke<void>("copy_shared_asset", { handle, relativePath }),
  revealSharedAsset: (handle: string, relativePath: string) =>
    invoke<void>("reveal_shared_asset", { handle, relativePath }),
  openInBlender: (handle: string, document: string, reference: string) =>
    invoke<void>("open_in_blender", { handle, document, reference }),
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
  revealProjectMedia: (handle: string, document: string, reference: string) =>
    invoke<void>("reveal_project_media", { handle, document, reference }),

  trimMedia: (
    handle: string,
    document: string,
    reference: string,
    start: number,
    end: number,
  ) =>
    invoke<Media>("trim_media", { handle, document, reference, start, end }),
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

  detectBlender: (overridePath?: string) =>
    invoke<BlenderInfo>("detect_blender", {
      overridePath: overridePath ?? null,
    }),
  apiSettings: () => invoke<ApiConfiguration>("get_api_settings"),
  modelCatalog: () => invoke<ModelCatalog>("get_model_catalog"),
  providerAuthorization: (providerId: string) =>
    invoke<string>("get_provider_authorization", { providerId }),
  saveStudioSettings: (
    configuration: ApiConfiguration,
    authorizations: Record<string, string>,
    blenderConfig: BlenderConfig,
  ) =>
    invoke<ModelCatalog>("save_studio_settings", {
      configuration,
      authorizations,
      blenderConfig,
    }),
  checkProviderBalance: (providerId: string) =>
    invoke<{ balance: string; platform: string }>("check_provider_balance", {
      providerId,
    }),

  synthesizeShotTts: (
    handle: string,
    episode: string,
    shotId: string,
    lineId?: string,
    routeId?: string,
    force = false,
  ) =>
    invoke<TtsJobRecord[]>("synthesize_shot_tts", {
      handle,
      episode,
      shotId,
      lineId: lineId ?? null,
      routeId: routeId ?? null,
      force,
    }),
  synthesizeEpisodeTts: (
    handle: string,
    episode: string,
    routeId?: string,
    force = false,
  ) =>
    invoke<TtsJobRecord[]>("synthesize_episode_tts", {
      handle,
      episode,
      routeId: routeId ?? null,
      force,
    }),
  importLineAudio: (
    handle: string,
    episode: string,
    shotId: string,
    lineId: string,
    source: string,
  ) =>
    invoke<TtsJobRecord>("import_line_audio", {
      handle,
      episode,
      shotId,
      lineId,
      source,
    }),

  submitRender: (handle: string, request: SubmitRenderRequest) =>
    invoke<SubmitRenderResult>("submit_render", { handle, request }),
  cancelRender: (episode: string, shotId: string) =>
    invoke<void>("cancel_render", { episode, shotId }),
  pollRender: (handle: string, taskId: string) =>
    invoke<RenderJobRecord>("poll_render", { handle, taskId }),
  importRenderedVideo: (
    handle: string,
    episode: string,
    shotId: string,
    source: string,
    tier: "preview" | "final" = "final",
  ) =>
    invoke<RenderJobRecord>("import_rendered_video", {
      handle,
      episode,
      shotId,
      source,
      tier,
    }),
  muxShotDialogue: (
    handle: string,
    episode: string,
    shotId: string,
    videoRef?: string,
  ) =>
    invoke<string>("mux_shot_dialogue", {
      handle,
      episode,
      shotId,
      videoRef: videoRef ?? null,
    }),
  mergeEpisode: (
    handle: string,
    episode: string,
    videos?: string[],
    note?: string,
    autoMux = true,
  ) =>
    invoke<MergeEpisodeResult>("merge_episode", {
      handle,
      episode,
      videos: videos ?? null,
      note: note ?? "",
      autoMux,
    }),

  listEpisodeRenderJobs: (handle: string, episode: string) =>
    invoke<RenderJobRecord[]>("list_episode_render_jobs", { handle, episode }),
  listAllRenderJobs: (handle: string, limit = 200) =>
    invoke<RenderJobRecord[]>("list_all_render_jobs", { handle, limit }),
  deleteRenderJob: (
    handle: string,
    document: string,
    shotId: string,
    taskId: string,
  ) => invoke<void>("delete_render_job", { handle, document, shotId, taskId }),
  listAllTtsJobs: (handle: string, limit = 200) =>
    invoke<TtsJobRecord[]>("list_all_tts_jobs", { handle, limit }),
  deleteTtsJob: (handle: string, taskId: string) =>
    invoke<void>("delete_tts_job", { handle, taskId }),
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

export async function chooseExecutable(title = "选择 blender.exe"): Promise<string | null> {
  if (!desktop) return null;
  const path = await open({
    directory: false,
    multiple: false,
    title,
    filters: [{ name: "可执行文件", extensions: ["exe"] }],
  });
  return typeof path === "string" ? path : null;
}

export async function chooseAudioFile(title = "选择音频文件"): Promise<string | null> {
  if (!desktop) return null;
  const path = await open({
    directory: false,
    multiple: false,
    title,
    filters: [{ name: "音频", extensions: ["wav", "mp3", "flac", "ogg", "m4a"] }],
  });
  return typeof path === "string" ? path : null;
}

export async function chooseVideoFile(title = "选择渲染结果 MP4"): Promise<string | null> {
  if (!desktop) return null;
  const path = await open({
    directory: false,
    multiple: false,
    title,
    filters: [{ name: "视频", extensions: ["mp4", "mov", "webm"] }],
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

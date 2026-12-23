export type ApiPlatformType = "autodl" | "qianwen" | "xiaoyunque" | "custom";
export type RouteModality = "tts" | "render";
export type RenderBackend =
  | "assemble"
  | "local_workbench"
  | "local_eevee"
  | "bundle_export"
  | "http_worker";
export type RenderEngine = "workbench" | "eevee" | "cycles";
export type AssetType =
  | "character"
  | "scene"
  | "prop"
  | "motion"
  | "texture"
  | "voice";
export type AssetKind =
  | "image"
  | "audio"
  | "video"
  | "model"
  | "motion"
  | "script"
  | "text"
  | "other";

export interface ProjectDefaults {
  fps: number;
  aspectRatio: string;
  previewWidth: number;
  previewHeight: number;
  finalWidth: number;
  finalHeight: number;
}

export interface ProjectMeta {
  id: string;
  name: string;
  formatVersion: number;
  layout: string;
  libraries: { characters?: string; voices?: string };
  defaults?: ProjectDefaults | null;
}

export interface Project {
  handle: string;
  root: string;
  metadata: ProjectMeta;
  warning: string | null;
}

export interface DocumentEntry {
  path: string;
  name: string;
}

export interface Snapshot {
  text: string;
  hash: string;
  readonly: boolean;
}

export interface Recent {
  name: string;
  path: string;
  createdAt?: string;
  updatedAt?: string;
}

export interface BlenderConfig {
  executablePath: string;
  detectedVersion: string;
  defaultEngine: RenderEngine;
  previewWidth: number;
  previewHeight: number;
  finalWidth: number;
  finalHeight: number;
  previewSamples: number;
  finalSamples: number;
  defaultFps: number;
  finalOutputMode: "png_sequence" | "mp4";
}

export interface BlenderInfo {
  found: boolean;
  executablePath: string;
  version: string;
  major: number;
  minor: number;
  source: string;
  warning: string | null;
  candidates: string[];
}

export interface PublicPreferences {
  recent: Recent[];
  newProjectDirectories?: {
    parent: string;
    characterDirectory?: string | null;
    voiceDirectory: string;
  } | null;
  dataDir: string;
  blender: BlenderConfig;
}

export interface Candidate {
  name: string;
  path: string;
}

export interface Media {
  reference: string;
  path: string | null;
  exists: boolean;
  kind: "image" | "audio" | "video";
  revision?: string | null;
}

export interface PlatformAccount {
  id: string;
  name: string;
  platform: ApiPlatformType;
  billingMode?: string;
  baseUrl: string;
  hasAuthorization: boolean;
  keyExpiresAt?: string;
}

export interface ApiProfile {
  id: string;
  name: string;
  type: ApiPlatformType;
  modality: RouteModality;
  providerId: string;
  model: string;
  submitUrl: string;
  queryUrl: string;
  hasAuthorization: boolean;
  notes?: string;
  tags?: string[];
}

export interface ApiConfiguration {
  schemaVersion: number;
  providers: PlatformAccount[];
  profiles: ApiProfile[];
  defaultTtsRouteId: string;
  defaultRenderRouteId: string;
}

export interface CatalogRoute {
  id: string;
  name: string;
  modality: RouteModality;
  platform: ApiPlatformType;
  platformLabel: string;
  providerId: string;
  providerName: string;
  model: string;
  adapterStatus: "ready" | "missing_endpoint" | "pending_adapter" | string;
  executable: boolean;
  hasAuthorization: boolean;
  isDefault: boolean;
  notes: string;
  tags: string[];
}

export interface ModelCatalog {
  providers: PlatformAccount[];
  routes: CatalogRoute[];
  defaultTtsRouteId: string;
  defaultRenderRouteId: string;
  blender: BlenderConfig;
}

export interface AssetVoiceConfig {
  refPath?: string;
  routeId?: string;
  voiceId?: string;
  speed?: number;
  pitch?: number;
}

export interface AssetRigConfig {
  armature?: string;
  mouthControl?: string;
  mouthTarget?: string;
  eyeBlinkTarget?: string;
  collections?: string[];
}

export interface AssetEntry {
  id: string;
  type: AssetType;
  name: string;
  file: string;
  format?: string;
  turnaround?: string | null;
  thumbnail?: string | null;
  voice?: AssetVoiceConfig | null;
  rig?: AssetRigConfig | null;
  cameras?: string[];
  actionName?: string;
  frameCount?: number | null;
  defaultScale?: [number, number, number];
  dependencies?: string[];
  tags?: string[];
  notes?: string;
}

export interface AssetCatalog {
  schemaVersion: number;
  assets: AssetEntry[];
}

export interface SharedAssetFile {
  name: string;
  category: string;
  relativePath: string;
  kind: AssetKind;
  extension: string;
  size: number;
  modifiedAt: string;
}

export interface EpisodeDefaults {
  fps: number;
  aspectRatio: string;
  previewWidth: number;
  previewHeight: number;
  finalWidth: number;
  finalHeight: number;
  leadInSec: number;
  tailOutSec: number;
}

export interface FinalExport {
  version: number;
  file: string;
  createdAt: string;
  note: string;
}

export interface CastMember {
  assetId: string;
  slot: string;
  position: [number, number, number];
  rotationDeg: [number, number, number];
  scale: [number, number, number];
  attachTo?: string | null;
  motionAssetId?: string | null;
  expression?: string;
  visible: boolean;
}

export interface CameraMove {
  type: "static" | "dolly" | "pan" | "orbit";
  endPosition?: [number, number, number] | null;
  endTarget?: [number, number, number] | null;
}

export interface CameraSpec {
  presetName?: string;
  position: [number, number, number];
  target: [number, number, number];
  lensMm: number;
  moveSpec?: CameraMove | null;
}

export interface DialogueLine {
  lineId: string;
  characterId: string;
  speaker: string;
  text: string;
  voiceOverride?: string | null;
  speed: number;
  emotion?: string;
  pauseAfterSec: number;
  startOffsetSec: number;
  audioFile?: string | null;
  audioHash?: string | null;
  durationSec?: number | null;
  lipSyncFile?: string | null;
  ttsStatus: string;
}

export interface ShotTiming {
  fps: number;
  durationMode: "auto_tts" | "manual";
  manualDurationSec?: number | null;
  durationSec: number;
  frameStart: number;
  frameEnd: number;
}

export interface ShotRenderState {
  assembledBlend?: string | null;
  selectedPreview?: string | null;
  selectedFinal?: string | null;
  selectedVideo?: string | null;
  lastElapsedMs?: number | null;
}

export interface ShotManifest {
  id: string;
  title: string;
  status: string;
  summary: string;
  sceneAssetId: string;
  cast: CastMember[];
  camera: CameraSpec;
  customScript?: string | null;
  lines: DialogueLine[];
  timing: ShotTiming;
  render: ShotRenderState;
  reviewStatus: string;
  reviewNote: string;
}

export type ShotPatch = Partial<Omit<ShotManifest, "id">> & {
  selectedPreview?: string;
  selectedFinal?: string;
  selectedVideo?: string;
  assembledBlend?: string;
};

export interface EpisodeStageSpec {
  sceneSummary?: string;
  entryHtml?: string;
  featuredAssetIds?: string[];
}

export interface EpisodeManifest {
  schemaVersion: number;
  episodeId: string;
  title: string;
  status: string;
  defaults: EpisodeDefaults;
  stage?: EpisodeStageSpec;
  finals: FinalExport[];
  shots: ShotManifest[];
  updatedAt: string;
}

export interface EpisodeSummary {
  episodeId: string;
  dirName: string;
  title: string;
  status: string;
  documentPath: string;
  shotCount: number;
  ttsReadyCount: number;
  lineCount: number;
  approvedShotCount: number;
  selectedVideoCount: number;
  finalCount: number;
  updatedAt: string;
}

export interface FolderFile {
  name: string;
  relativePath: string;
  folder: string;
  kind: AssetKind;
  size: number;
  modifiedAt: string;
}

export interface EpisodeDetail {
  dirName: string;
  documentPath: string;
  manifest: EpisodeManifest;
  scriptText: string;
  scriptHash: string;
  hasNotes: boolean;
  stageEntryPath: string;
  stageEntryExists: boolean;
  files: Record<string, FolderFile[]>;
  totalRenderJobs: number;
  totalTtsJobs: number;
  shotRenderCounts: Record<string, number>;
}

export interface RenderJobRecord {
  taskId: string;
  document: string;
  shotId: string;
  tier: string;
  backend: string;
  engine: string;
  resolution: string;
  fps: number;
  samples: number;
  frameStart: number;
  frameEnd: number;
  sceneFile: string;
  scriptFile?: string | null;
  jobSpecJson: string;
  status: string;
  progressFrame: number;
  progressTotal: number;
  elapsedMs?: number | null;
  blenderVersion?: string | null;
  remoteUrl?: string | null;
  localFile?: string | null;
  logFile?: string | null;
  error?: string | null;
  providerId?: string | null;
  profileId?: string | null;
  submitUrl?: string | null;
  createdAt: string;
  startedAt?: string | null;
  finishedAt?: string | null;
  updatedAt: string;
}

export interface TtsJobRecord {
  taskId: string;
  document: string;
  shotId: string;
  lineId: string;
  characterId: string;
  speaker: string;
  text: string;
  textHash: string;
  providerId?: string | null;
  profileId?: string | null;
  platform?: string | null;
  model?: string | null;
  voiceRef: string;
  submitUrl?: string | null;
  status: string;
  remoteUrl?: string | null;
  localFile?: string | null;
  durationSec?: number | null;
  lipSyncFile?: string | null;
  elapsedMs?: number | null;
  error?: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface SubmitRenderRequest {
  episode: string;
  shotId: string;
  backend: RenderBackend;
  tier?: "preview" | "final" | "assemble" | "bundle";
  engine?: RenderEngine;
  width?: number;
  height?: number;
  samples?: number;
  outputMode?: "mp4" | "png_sequence";
  route?: string;
}

export interface ExportedBundle {
  bundleDirRel: string;
  archiveRel?: string | null;
  absolutePath: string;
}

export interface SubmitRenderResult {
  record: RenderJobRecord;
  bundle?: ExportedBundle | null;
}

export interface MergeEpisodeResult {
  episodeDir: string;
  version: number;
  file: string;
  clipCount: number;
  manifest: EpisodeManifest;
}

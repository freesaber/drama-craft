export type ProjectVideoModel = "h3" | "wan" | "seedance";
export type SupportedVideoModel = ProjectVideoModel;
export type WanTaskMode = "first_frame" | "reference";
export type ApiPlatformType = "autodl" | "qianwen" | "xiaoyunque";
export type GenerationTier = "draft" | "final" | "manual";

export interface GenerationPolicy {
  primaryRouteId: string;
  fallbackRouteIds: string[];
  draftResolution: string;
  finalResolution: string;
  maxDraftAttempts: number;
  maxFinalAttempts: number;
  maxEpisodeJobs: number;
  requireScriptApproval: boolean;
  requireUpscaleApproval: boolean;
}

export type GenerationPolicyOverride = Partial<GenerationPolicy>;

export interface ProjectMeta {
  id: string;
  name: string;
  formatVersion: number;
  layout: string;
  libraries: { characters?: string; voices?: string };
  policy?: GenerationPolicyOverride | null;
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

export interface PublicPreferences {
  recent: Recent[];
  newProjectDirectories?: {
    parent: string;
    characterDirectory?: string | null;
    voiceDirectory: string;
  } | null;
  dataDir: string;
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
}

export interface ApiProfile {
  id: string;
  name: string;
  type: ApiPlatformType;
  providerId: string;
  /** 可选提示词参考族标签（不再锁定项目） */
  modelFamilies: ProjectVideoModel[];
  submitUrl: string;
  queryUrl: string;
  uploadUrl?: string;
  resolutions: string;
  defaultSeed: string;
  model?: string;
  audio?: boolean;
  watermark?: boolean;
  promptExtend?: boolean;
  hasAuthorization: boolean;
  notes?: string;
  tags?: string[];
}

export interface GenerationSettings {
  schemaVersion?: number;
  providers: PlatformAccount[];
  profiles: ApiProfile[];
  activeProfileId: string;
  activeProfileIds?: Record<string, string>;
  defaultResolution: string;
  policy?: GenerationPolicy;
}

export type AudioApiPlatformType = "autodl";
export interface AudioApiProfile {
  id: string;
  name: string;
  type: AudioApiPlatformType;
  submitUrl: string;
  queryUrl: string;
  hasAuthorization: boolean;
}

export interface AudioSettings {
  profiles: AudioApiProfile[];
  activeProfileId: string;
}

export interface GenerationProviderBinding {
  profileId: string;
  submitUrl: string;
}

export interface GenerationRecord {
  taskId: string;
  document: string;
  shotId: string;
  status: string;
  prompt: string;
  duration: number;
  resolution: string;
  seed: number | null;
  imageRefs: string[];
  audioRefs: string[];
  remoteUrl: string | null;
  localFile: string | null;
  error: string | null;
  createdAt: string;
  updatedAt: string;
  provider: GenerationProviderBinding | null;
  tier?: GenerationTier | string | null;
  platform?: string | null;
  model?: string | null;
}

export interface ManualSubmitPayload {
  episode: string;
  shotId: string;
  routeId: string;
  tier?: GenerationTier;
  resolution: string;
  duration: number;
  prompt: string;
  seed: number | null;
  taskMode?: WanTaskMode;
  imageRefs: string[];
  audioRefs: string[];
}

export interface SubmitVideoResult {
  record: GenerationRecord;
  routeId: string;
  routeName: string;
  platform: string;
  model: string;
  tier: string;
}

export interface ApprovalState {
  approved: boolean;
  updatedAt?: string | null;
  note: string;
}

export interface EpisodeApprovals {
  script: ApprovalState;
  upscale: ApprovalState;
}

export interface FinalExport {
  version: number;
  file: string;
  createdAt: string;
  note: string;
}

export interface ShotManifest {
  id: string;
  title: string;
  status: string;
  summary: string;
  prompt: string;
  duration: number;
  aspectRatio: string;
  preferredRoute: string;
  taskMode: string;
  firstFrame?: string | null;
  imageRefs: string[];
  audioRefs: string[];
  selectedDraft?: string | null;
  selectedFinal?: string | null;
  selectedVideo?: string | null;
  reviewStatus: string;
  reviewNote: string;
  contactSheet?: string | null;
}

export type ShotPatch = Partial<Omit<ShotManifest, "id">> & {
  firstFrame?: string;
  selectedDraft?: string;
  selectedFinal?: string;
  selectedVideo?: string;
  contactSheet?: string;
};

export interface EpisodeManifest {
  schemaVersion: number;
  episodeId: string;
  title: string;
  status: string;
  approvals: EpisodeApprovals;
  policy?: GenerationPolicyOverride | null;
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
  approvals: EpisodeApprovals;
  shotCount: number;
  approvedShotCount: number;
  selectedVideoCount: number;
  finalCount: number;
  updatedAt: string;
}

export interface FolderFile {
  name: string;
  relativePath: string;
  folder: string;
  kind: "image" | "audio" | "video" | "text" | "other";
  size: number;
  modifiedAt: string;
}

export interface ShotAttemptCounts {
  draft: number;
  finalTier: number;
  manual: number;
  total: number;
}

export interface EpisodeDetail {
  dirName: string;
  documentPath: string;
  manifest: EpisodeManifest;
  scriptText: string;
  scriptHash: string;
  hasNotes: boolean;
  files: Record<string, FolderFile[]>;
  totalJobs: number;
  shotAttempts: Record<string, ShotAttemptCounts>;
}

export interface SharedAssetFile {
  name: string;
  category: string;
  relativePath: string;
  kind: "image" | "audio" | "video" | "text" | "other";
  size: number;
  modifiedAt: string;
}

export interface MergeEpisodeResult {
  episodeDir: string;
  version: number;
  file: string;
  clipCount: number;
  manifest: EpisodeManifest;
}

export interface CatalogRoute {
  id: string;
  name: string;
  platform: ApiPlatformType;
  platformLabel: string;
  providerId: string;
  providerName: string;
  model: string;
  modelFamilies: string[];
  resolutions: string[];
  hasAuthorization: boolean;
  role: string;
  notes: string;
  tags: string[];
  capabilities: {
    durationHint: string;
    supportsFirstFrame: boolean;
    supportsMultiImage: boolean;
    supportsAudio: boolean;
    supportsSeed: boolean;
  };
}

export interface ModelCatalog {
  providers: PlatformAccount[];
  routes: CatalogRoute[];
  policy: GenerationPolicy;
  availableGuides: string[];
}

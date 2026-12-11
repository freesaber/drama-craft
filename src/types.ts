export type ProjectVideoModel = "h3" | "wan" | "seedance";
export type SupportedVideoModel = ProjectVideoModel;
export type WanTaskMode = "first_frame" | "reference";

export interface Project {
  handle: string;
  root: string;
  metadata: {
    id: string;
    name: string;
    formatVersion: number;
    layout: string;
    videoModel?: ProjectVideoModel;
    libraries: { characters?: string; voices: string };
  };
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
  videoModel?: ProjectVideoModel;
  createdAt?: string;
  updatedAt?: string;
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
export interface FrameVersion {
  id: string;
  archivedReference: string;
  archivedAt: string;
}
export type ApiPlatformType = "autodl" | "qianwen" | "xiaoyunque";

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
  /** 所属平台类型；由关联的 PlatformAccount 同步 */
  type: ApiPlatformType;
  /** 关联的平台账号 ID（共享密钥） */
  providerId: string;
  /** 适用的项目模型族（h3 / wan / seedance），决定该路由可用于哪些项目 */
  modelFamilies: ProjectVideoModel[];
  /** 提交任务完整 URL，无默认 */
  submitUrl: string;
  /** 查询任务 URL，可用 {task_id} 占位；无默认 */
  queryUrl: string;
  /** 上传素材 URL（小云雀使用） */
  uploadUrl?: string;
  /** resolution 下拉选项，JSON 字符串数组 */
  resolutions: string;
  /** 生成面板 seed 默认值（仅 AutoDL） */
  defaultSeed: string;
  /** 远端模型名称（千问 / 小云雀使用） */
  model?: string;
  /** 是否生成音轨（仅千问，默认 true） */
  audio?: boolean;
  /** 是否添加水印（仅千问，默认 false） */
  watermark?: boolean;
  /** 是否自动扩写提示词（千问 Wan 3.0 等使用，默认 false） */
  promptExtend?: boolean;
  hasAuthorization: boolean;
}
export interface GenerationSettings {
  schemaVersion?: number;
  providers: PlatformAccount[];
  profiles: ApiProfile[];
  activeProfileId: string;
  activeProfileIds?: Record<string, string>;
  defaultResolution: string;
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
export interface AudioRecord {
  taskId: string;
  status: string;
  localFile: string | null;
  error: string | null;
}
export interface GenerationInput {
  document: string;
  shotId: string;
  prompt: string;
  duration: number;
  resolution: string;
  seed: number | null;
  imageRefs: string[];
  audioRefs: string[];
  taskMode?: WanTaskMode;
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
}
export interface GenerationProviderBinding {
  profileId: string;
  submitUrl: string;
}
export interface GenerationVideoSource {
  taskId: string;
  localFile: string;
  resolution: string;
  provider: GenerationProviderBinding | null;
}
export type BatchJobType = "generation" | "audio" | "merge";
export interface BatchJobItemInput {
  shotId: string;
  shotTitle: string;
  prompt: string;
  duration: number;
  resolution: string;
  seed: number | null;
  imageRefs: string[];
  audioRefs: string[];
  sourceTaskId?: string;
  taskMode?: WanTaskMode;
}
export interface MergeShotInput {
  shotId: string;
  shotTitle: string;
  localFile: string;
  duration: number;
  resolution: string;
}
export interface MergeEpisodeInput {
  document: string;
  name: string;
  items: MergeShotInput[];
}
export interface CreateBatchJobInput {
  jobType: BatchJobType;
  name: string;
  document: string;
  delayHours: number;
  items: BatchJobItemInput[];
  profileId?: string;
}
export interface BatchJobItem {
  itemId: string;
  jobId: string;
  shotId: string;
  shotTitle: string;
  status: string;
  prompt: string;
  duration: number;
  resolution: string;
  seed: number | null;
  imageRefs: string[];
  audioRefs: string[];
  generationTaskId: string | null;
  submittedAt: string | null;
  localFile: string | null;
  error: string | null;
  sortOrder: number;
  createdAt: string;
  updatedAt: string;
  appliedAt: string | null;
  provider: GenerationProviderBinding | null;
  taskMode?: WanTaskMode | null;
}
export interface BatchJob {
  jobId: string;
  jobType: BatchJobType | string;
  name: string;
  document: string;
  status: string;
  scheduledAt: string;
  createdAt: string;
  updatedAt: string;
  itemTotal: number;
  itemCompleted: number;
  itemCancelled: number;
  itemFailed: number;
  items: BatchJobItem[];
  resultFile?: string | null;
}
export interface BatchAdvanceResult {
  submitted: BatchJobItem | null;
  jobs: BatchJob[];
}
export interface Shot {
  id: string;
  title: string;
  offset: number;
  line: number;
  end: number;
  headingEnd: number;
  depth: number;
}

export interface SourceRange {
  start: number;
  end: number;
}
export interface SourceField {
  value: string;
  syntax?: "inline" | "angle" | "url" | "parameter" | "title";
  range?: SourceRange;
  ambiguous?: boolean;
  // Missing fields are inserted only after explicit user editing.
  insertion?: { offset: number; before: string; after: string };
  fence?: { marker: string; info: string };
  padding?: { before: string; after: string };
}
export type BoardField =
  | "title"
  | "story"
  | "framePrompt"
  | "videoPrompt"
  | "duration"
  | "resolution"
  | "frameFile"
  | "videoFile";
export interface FrameAssetItem {
  label: string;
  name: string;
  reference: string;
}
export interface ShotCard extends Shot {
  fields: Record<BoardField, SourceField>;
  frameAssets: FrameAssetItem[];
  tempAssets: FrameAssetItem[];
  /** Upload slots from the video-generation mapping table, in document order. */
  videoInputs: {
    param: string;
    tag: string;
    reference: string;
    kind: "image" | "audio";
  }[];
  references: { reference: string; field: SourceField }[];
  diagnostics: string[];
}
export interface Storyboard {
  source: string;
  episode: EpisodeData;
  cards: ShotCard[];
  sections: (
    { kind: "shot"; index: number } | { kind: "document"; range: SourceRange }
  )[];
  diagnostics: string[];
}

export interface CharacterData {
  id: string;
  name: string;
  description: string;
  image: string | null;
  imagePrompt: string;
  voice: string | null;
}
export interface EpisodeAsset {
  id: string;
  name: string;
  kind: string;
  reference: string | null;
  note: string;
  prompt: string;
}
export interface DialogueData {
  shotId: string;
  characterId: string;
  characterName: string;
  text: string;
}
export interface EpisodeData {
  format: "v1" | "document" | "unsupported";
  title: string;
  summary: string;
  characters: CharacterData[];
  assets: EpisodeAsset[];
  dialogues: DialogueData[];
  castByShot: Record<string, string[]>;
  diagnostics: string[];
}
export interface SourcePatch {
  source: string;
  range: SourceRange;
  replacement: string;
}

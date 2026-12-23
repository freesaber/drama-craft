import { useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, errorMessage } from "./api";
import { ui } from "./i18n";
import ManualGenerateModal from "./ManualGenerateModal";
import MergeDialog from "./MergeDialog";
import Preview, { Asset } from "./Preview";
import VideoPlayerModal from "./VideoPlayerModal";
import VideoTrimModal from "./VideoTrimModal";
import type {
  EpisodeDetail,
  GenerationPolicy,
  GenerationRecord,
  GenerationSettings,
  Project,
  SharedAssetFile,
  ShotManifest,
} from "./types";
import { DEFAULT_GENERATION_POLICY } from "./videoWorkflows";

const FOLDERS = ["素材", "制作", "验收", "配音", "音轨", "字幕"] as const;

function isTerminal(status: string) {
  return [
    "completed",
    "success",
    "succeeded",
    "failed",
    "error",
    "cancelled",
    "canceled",
    "unknown",
    "download_failed",
  ].includes(status.toLowerCase());
}

function formatBytes(bytes: number) {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export default function EpisodeWorkbench({
  project,
  detail,
  records,
  sharedAssets,
  settings,
  effectivePolicy,
  refreshKey,
  onReload,
  onNotify,
  onError,
  onOpenSettings,
  onOpenDoc,
}: {
  project: Project;
  detail: EpisodeDetail;
  records: GenerationRecord[];
  sharedAssets: SharedAssetFile[];
  settings: GenerationSettings;
  effectivePolicy?: GenerationPolicy;
  refreshKey: number;
  onReload: () => Promise<void>;
  onNotify: (msg: string) => void;
  onError: (msg: string) => void;
  onOpenSettings: () => void;
  onOpenDoc: (relativePath: string) => void;
}) {
  const policy = effectivePolicy ?? settings.policy ?? DEFAULT_GENERATION_POLICY;
  const { manifest } = detail;

  const [subTab, setSubTab] = useState<"review" | "script" | "files" | "finals">("review");
  const [activeFolder, setActiveFolder] = useState<string>("素材");
  const [expandedShot, setExpandedShot] = useState<string | null>(null);
  const [historyPreviewTaskId, setHistoryPreviewTaskId] = useState<string | null>(null);
  const [manualShot, setManualShot] = useState<ShotManifest | null>(null);
  const [playerTarget, setPlayerTarget] = useState<{
    reference: string;
    title: string;
    expectedKind?: "video" | "audio";
    generation?: {
      prompt: string;
      duration: number;
      resolution: string;
      seed: number | null;
      taskId?: string | null;
      createdAt?: string | null;
    };
  } | null>(null);
  const [trimRef, setTrimRef] = useState<string | null>(null);
  const [mediaRevision, setMediaRevision] = useState(0);
  const [refAvailability, setRefAvailability] = useState<Record<string, boolean>>({});
  const [copiedKey, setCopiedKey] = useState("");
  const [shotCardTabs, setShotCardTabs] = useState<Record<string, "video" | "frame">>({});
  const effectiveRefreshKey = refreshKey + mediaRevision;

  async function handleUploadShotVideo(shot: ShotManifest) {
    try {
      const picked = await open({
        multiple: false,
        title: `上传视频：${shot.id} · ${shot.title}`,
        filters: [
          { name: "视频", extensions: ["mp4", "mov", "webm", "mkv", "m4v"] },
        ],
      });
      if (!picked || Array.isArray(picked)) return;
      const extMatch = picked.match(/\.([a-zA-Z0-9]+)$/);
      const ext = (extMatch?.[1] || "mp4").toLowerCase();
      const now = new Date();
      const pad = (n: number) => String(n).padStart(2, "0");
      const stamp = `${now.getFullYear()}${pad(now.getMonth() + 1)}${pad(now.getDate())}-${pad(now.getHours())}${pad(now.getMinutes())}${pad(now.getSeconds())}`;
      const targetRef = `制作/${manifest.episodeId}_${shot.id}_upload_${stamp}.${ext}`;
      setBusyShotId(shot.id);
      await api.replaceProjectMedia(
        project.handle,
        detail.documentPath,
        picked,
        targetRef,
      );
      await api.upsertShot(project.handle, detail.dirName, shot.id, {
        selectedVideo: targetRef,
      });
      setMediaRevision((v) => v + 1);
      await onReload();
      onNotify(`已上传并设为 ${shot.id} 当前视频`);
    } catch (e) {
      onError(errorMessage(e));
    } finally {
      setBusyShotId(null);
    }
  }

  async function handleReplaceShotMedia(refPath: string, isAudio = false) {
    const filters = isAudio
      ? [{ name: "音频", extensions: ["mp3", "wav", "m4a", "flac"] }]
      : [{ name: "图片", extensions: ["png", "jpg", "jpeg", "webp"] }];
    try {
      const picked = await open({
        multiple: false,
        title: `选择要覆盖的素材：${refPath.replace(/.*[/\\]/, "")}`,
        filters,
      });
      if (!picked || Array.isArray(picked)) return;
      await api.replaceProjectMedia(
        project.handle,
        detail.documentPath,
        picked,
        refPath,
      );
      setRefAvailability((prev) => ({ ...prev, [refPath]: true }));
      setMediaRevision((v) => v + 1);
      onNotify("素材已覆盖更新");
    } catch (e) {
      onError(errorMessage(e));
    }
  }

  async function handleCopyShotMedia(refPath: string, key: string) {
    try {
      await api.copyProjectMedia(project.handle, detail.documentPath, refPath);
      setCopiedKey(key);
      window.setTimeout(() => {
        setCopiedKey((prev) => (prev === key ? "" : prev));
      }, 1500);
    } catch (e) {
      onError(errorMessage(e));
    }
  }

  async function handleCopyShotMediaBatch(refs: string[], key: string) {
    try {
      const count = await api.copyProjectMediaBatch(
        project.handle,
        detail.documentPath,
        refs,
      );
      setCopiedKey(`${key}:${count}`);
      window.setTimeout(() => {
        setCopiedKey((prev) => (prev.startsWith(`${key}:`) ? "" : prev));
      }, 1500);
    } catch (e) {
      onError(errorMessage(e));
    }
  }

  async function handleRevealShotMedia(refPath: string) {
    try {
      await api.revealProjectMedia(project.handle, detail.documentPath, refPath);
    } catch (e) {
      onError(errorMessage(e));
    }
  }

  async function handleCopyPromptText(text: string, key: string) {
    try {
      await navigator.clipboard.writeText(text);
      setCopiedKey(key);
      window.setTimeout(() => {
        setCopiedKey((prev) => (prev === key ? "" : prev));
      }, 1500);
    } catch (e) {
      onError(errorMessage(e));
    }
  }
  const [noteDrafts, setNoteDrafts] = useState<Record<string, string>>({});
  const [scriptEditing, setScriptEditing] = useState(false);
  const [scriptDraft, setScriptDraft] = useState(detail.scriptText);
  const [busyShotId, setBusyShotId] = useState<string | null>(null);
  const [showMergeDialog, setShowMergeDialog] = useState(false);

  useEffect(() => {
    if (!scriptEditing) {
      setScriptDraft(detail.scriptText);
    }
  }, [detail.scriptText, scriptEditing]);

  useEffect(() => {
    setNoteDrafts({});
    setScriptEditing(false);
    setExpandedShot(null);
    setHistoryPreviewTaskId(null);
  }, [detail.dirName]);

  const recordsByShot = useMemo(() => {
    const map: Record<string, GenerationRecord[]> = {};
    for (const r of records) {
      (map[r.shotId] ??= []).push(r);
    }
    return map;
  }, [records]);

  const activeRecordsCount = useMemo(
    () => records.filter((r) => !isTerminal(r.status)).length,
    [records],
  );

  // Auto-poll active tasks for this episode every 4s
  useEffect(() => {
    if (activeRecordsCount === 0) return;
    const timer = window.setInterval(() => {
      void api
        .pollAllActive(project.handle, detail.dirName)
        .then(() => onReload())
        .catch(() => {});
    }, 4000);
    return () => window.clearInterval(timer);
  }, [activeRecordsCount, detail.dirName, onReload, project.handle]);

  const availableImages = useMemo(() => {
    const local = (detail.files["素材"] ?? [])
      .filter((f) => f.kind === "image")
      .map((f) => f.relativePath);
    const shared = sharedAssets
      .filter((f) => f.kind === "image")
      .map((f) => f.relativePath);
    return [...local, ...shared];
  }, [detail.files, sharedAssets]);

  const availableAudios = useMemo(() => {
    const local = [
      ...(detail.files["配音"] ?? []),
      ...(detail.files["音轨"] ?? []),
    ]
      .filter((f) => f.kind === "audio")
      .map((f) => f.relativePath);
    const shared = sharedAssets
      .filter((f) => f.kind === "audio")
      .map((f) => f.relativePath);
    return [...local, ...shared];
  }, [detail.files, sharedAssets]);

  const updateShot = async (shotId: string, patch: Record<string, unknown>, message?: string) => {
    setBusyShotId(shotId);
    try {
      await api.upsertShot(project.handle, detail.dirName, shotId, patch);
      await onReload();
      if (message) onNotify(message);
    } catch (e) {
      onError(errorMessage(e));
    } finally {
      setBusyShotId(null);
    }
  };

  const selectVersion = async (shot: ShotManifest, record: GenerationRecord) => {
    if (!record.localFile) return;
    const tier = record.tier ?? "manual";
    const patch: Record<string, unknown> = { selectedVideo: record.localFile };
    if (tier === "draft") patch.selectedDraft = record.localFile;
    if (tier === "final") patch.selectedFinal = record.localFile;
    await updateShot(
      shot.id,
      patch,
      `已将 ${record.localFile.replace(/.*[/\\]/, "")} 设为 ${shot.id} 当前视频`,
    );
  };

  useEffect(() => {
    if (!expandedShot || playerTarget || trimRef || showMergeDialog) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setExpandedShot(null);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [expandedShot, playerTarget, trimRef, showMergeDialog]);

  const activeHistoryShot = useMemo(
    () =>
      expandedShot
        ? manifest.shots.find((item) => item.id === expandedShot) ?? null
        : null,
    [expandedShot, manifest.shots],
  );
  const activeHistoryList = useMemo(
    () => (activeHistoryShot ? recordsByShot[activeHistoryShot.id] ?? [] : []),
    [activeHistoryShot, recordsByShot],
  );
  const activeHistoryRecord = useMemo(() => {
    if (!activeHistoryShot || !activeHistoryList.length) return null;
    if (historyPreviewTaskId) {
      const matched = activeHistoryList.find(
        (rec) => rec.taskId === historyPreviewTaskId,
      );
      if (matched) return matched;
    }
    const selectedRec = activeHistoryList.find(
      (rec) =>
        Boolean(rec.localFile) && activeHistoryShot.selectedVideo === rec.localFile,
    );
    if (selectedRec) return selectedRec;
    return activeHistoryList.find((rec) => Boolean(rec.localFile)) ?? activeHistoryList[0];
  }, [activeHistoryShot, activeHistoryList, historyPreviewTaskId]);

  const makeContactSheet = async (shot: ShotManifest, videoRef: string) => {
    setBusyShotId(shot.id);
    try {
      const sheet = await api.extractContactSheet(
        project.handle,
        detail.dirName,
        videoRef,
        3,
        2,
      );
      await api.upsertShot(project.handle, detail.dirName, shot.id, {
        contactSheet: sheet,
      });
      await onReload();
      onNotify("已生成抽帧预览");
    } catch (e) {
      onError(errorMessage(e));
    } finally {
      setBusyShotId(null);
    }
  };

  const deleteVersion = async (shot: ShotManifest, record: GenerationRecord) => {
    setBusyShotId(shot.id);
    try {
      await api.deleteGeneration(
        project.handle,
        record.document,
        shot.id,
        record.taskId,
      );
      await onReload();
      onNotify("已删除该历史版本");
    } catch (e) {
      onError(errorMessage(e));
    } finally {
      setBusyShotId(null);
    }
  };

  const pollOne = async (taskId: string) => {
    try {
      await api.pollGeneration(project.handle, taskId);
      await onReload();
    } catch (e) {
      onError(errorMessage(e));
    }
  };

  const saveScript = async () => {
    try {
      await api.save(
        project.handle,
        detail.documentPath,
        scriptDraft,
        detail.scriptHash,
      );
      setScriptEditing(false);
      await onReload();
      onNotify("剧本已保存");
    } catch (e) {
      onError(errorMessage(e));
    }
  };

  const mergeableCount = manifest.shots.filter(
    (s) => s.status !== "discarded" && s.selectedVideo,
  ).length;
  const epFullDir = `${project.root.replace(/[\\/]+$/, "")}\\episodes\\${detail.dirName}`;

  return (
    <div className="episode-workbench">
      <header className="episode-header">
        <div>
          <div className="episode-title-row">
            <h2>
              第 {manifest.episodeId} 集 · {manifest.title}
            </h2>
            <span className={`pill status-${manifest.status}`}>
              {ui.labels.episodeStatus(manifest.status)}
            </span>
            {activeRecordsCount > 0 && (
              <span className="pill status-running">
                生成中 {activeRecordsCount}
              </span>
            )}
          </div>
          <p className="muted">
            分镜 {manifest.shots.length}（已选视频 {mergeableCount}）· 本集已生成 {detail.totalJobs} / {policy.maxEpisodeJobs} 次
          </p>
        </div>

        <div className="inline-actions">
          <button type="button" onClick={() => void api.openDirectory(epFullDir)}>
            打开目录
          </button>
          <button
            type="button"
            className="primary-button"
            disabled={manifest.shots.length === 0}
            onClick={() => setShowMergeDialog(true)}
          >
            合并成片 ({mergeableCount})
          </button>
        </div>
      </header>

      <div className="episode-subtabs">
        <div className="mode-switch" role="tablist">
          <button
            type="button"
            role="tab"
            aria-selected={subTab === "review"}
            aria-pressed={subTab === "review"}
            onClick={() => setSubTab("review")}
          >
            审片台 ({manifest.shots.length})
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={subTab === "script"}
            aria-pressed={subTab === "script"}
            onClick={() => setSubTab("script")}
          >
            剧本阅读
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={subTab === "files"}
            aria-pressed={subTab === "files"}
            onClick={() => setSubTab("files")}
          >
            本集文件
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={subTab === "finals"}
            aria-pressed={subTab === "finals"}
            onClick={() => setSubTab("finals")}
          >
            成片 ({manifest.finals.length})
          </button>
        </div>
        <div className="inline-actions">
          {detail.hasNotes && (
            <button
              type="button"
              className="text-button"
              onClick={() => onOpenDoc(`episodes/${detail.dirName}/制作说明.md`)}
            >
              查看制作说明
            </button>
          )}
          <button
            type="button"
            className="text-button"
            onClick={() => onOpenDoc(`episodes/${detail.dirName}/manifest.json`)}
          >
            编辑分镜数据
          </button>
        </div>
      </div>

      {subTab === "review" && (
        <div className="shot-review-list">
          {!manifest.shots.length ? (
            <div className="empty-panel">
              <p className="muted">
                本集还没有分镜。可让 AI 助手生成 剧本.md 与 manifest.json。
              </p>
            </div>
          ) : (
            manifest.shots.map((shot) => {
              const history = recordsByShot[shot.id] ?? [];
              const counts = detail.shotAttempts[shot.id] ?? {
                draft: 0,
                finalTier: 0,
                manual: 0,
                total: 0,
              };
              const isBusy = busyShotId === shot.id;
              const noteValue =
                noteDrafts[shot.id] !== undefined ? noteDrafts[shot.id] : shot.reviewNote;
              const noteDirty = noteValue !== shot.reviewNote;
              const frameRef = shot.firstFrame || shot.imageRefs[0] || "";

              return (
                <article
                  key={shot.id}
                  className={`shot-review-card review-${shot.reviewStatus}`}
                >
                  <header className="shot-card-head">
                    <div className="shot-card-title">
                      <strong>{shot.id}</strong>
                      <span>{shot.title || "未命名镜头"}</span>
                      <span className="pill">
                        {ui.generation.durationLabel(shot.duration)}
                      </span>
                      <span className={`pill status-${shot.status}`}>
                        {ui.labels.shotStatus(shot.status)}
                      </span>
                      <span className={`pill review-pill-${shot.reviewStatus}`}>
                        {ui.labels.reviewStatus(shot.reviewStatus)}
                      </span>
                      <span className="muted">
                        低清 {counts.draft}/{policy.maxDraftAttempts} · 高清 {counts.finalTier}/{policy.maxFinalAttempts}
                        {counts.manual ? ` · 手动 ${counts.manual}` : ""}
                      </span>
                    </div>
                    <div className="inline-actions">
                      <button
                        type="button"
                        disabled={isBusy}
                        onClick={() => setManualShot(shot)}
                      >
                        手动生成
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          setExpandedShot(shot.id);
                          setHistoryPreviewTaskId(null);
                        }}
                      >
                        历史版本 ({history.length})
                      </button>
                    </div>
                  </header>

                  {shot.summary && <p className="shot-summary">{shot.summary}</p>}

                  <div className="shot-mode-bar">
                    <div className="mode-switch shot-mode-switch">
                      <button
                        type="button"
                        aria-pressed={(shotCardTabs[shot.id] ?? "video") === "video"}
                        onClick={() =>
                          setShotCardTabs((prev) => ({ ...prev, [shot.id]: "video" }))
                        }
                      >
                        视频
                      </button>
                      <button
                        type="button"
                        aria-pressed={(shotCardTabs[shot.id] ?? "video") === "frame"}
                        onClick={() =>
                          setShotCardTabs((prev) => ({ ...prev, [shot.id]: "frame" }))
                        }
                      >
                        首帧
                      </button>
                    </div>
                  </div>

                  {(shotCardTabs[shot.id] ?? "video") === "frame" ? (
                    <div className="shot-main-layout">
                      <div className="shot-left-pane">
                        <div className="shot-refs-section shot-refs-fill">
                          <div className="slot-label">
                            首帧参考图（{(shot.firstFrameImageRefs ?? []).length}）
                            {(shot.firstFrameImageRefs ?? []).length > 0 && (
                              <span className="slot-actions">
                                <button
                                  type="button"
                                  className="text-button"
                                  onClick={() =>
                                    void handleCopyShotMediaBatch(
                                      shot.firstFrameImageRefs ?? [],
                                      `${shot.id}:ffbatch`,
                                    )
                                  }
                                >
                                  {copiedKey.startsWith(`${shot.id}:ffbatch:`)
                                    ? `已复制 ${copiedKey.split(":").pop()} 张`
                                    : "全部复制"}
                                </button>
                              </span>
                            )}
                          </div>
                          {(shot.firstFrameImageRefs ?? []).length > 0 ? (
                            <div className="shot-ref-grid">
                              {(shot.firstFrameImageRefs ?? []).map((refPath, idx) => {
                                const exists = refAvailability[refPath] !== false;
                                const copyKey = `${shot.id}:ffimg:${idx}`;
                                const fileName = refPath.replace(/.*[/\\]/, "");
                                return (
                                  <div key={refPath} className="shot-ref-card">
                                    <div className="shot-ref-tag">
                                      <span>图片{idx + 1}</span>
                                      <span className="shot-ref-name" title={refPath}>
                                        {fileName}
                                      </span>
                                    </div>
                                    <div className="shot-ref-thumb">
                                      <Asset
                                        project={project}
                                        document={detail.documentPath}
                                        reference={refPath}
                                        refreshKey={effectiveRefreshKey}
                                        hero
                                        compact
                                        hideAvailableState
                                        onAvailability={(ok) =>
                                          setRefAvailability((prev) =>
                                            prev[refPath] === ok
                                              ? prev
                                              : { ...prev, [refPath]: ok },
                                          )
                                        }
                                      />
                                    </div>
                                    <div className="shot-ref-actions">
                                      <button
                                        type="button"
                                        onClick={() => void handleReplaceShotMedia(refPath, false)}
                                      >
                                        {exists ? "替换" : "上传"}
                                      </button>
                                      <button
                                        type="button"
                                        disabled={!exists}
                                        onClick={() => void handleCopyShotMedia(refPath, copyKey)}
                                      >
                                        {copiedKey === copyKey ? "已复制" : "复制"}
                                      </button>
                                      <button
                                        type="button"
                                        onClick={() => void handleRevealShotMedia(refPath)}
                                      >
                                        打开
                                      </button>
                                    </div>
                                  </div>
                                );
                              })}
                            </div>
                          ) : (
                            <div className="media-placeholder">尚未登记首帧参考图</div>
                          )}
                        </div>
                      </div>

                      <div className="shot-right-pane">
                        <div className="shot-media-slot shot-video-slot">
                          <div className="slot-label">
                            首帧成图
                            {frameRef && (
                              <span className="slot-actions">
                                <button
                                  type="button"
                                  className="text-button"
                                  onClick={() => void handleReplaceShotMedia(frameRef, false)}
                                >
                                  {refAvailability[frameRef] !== false ? "替换" : "上传"}
                                </button>
                                <button
                                  type="button"
                                  className="text-button"
                                  disabled={refAvailability[frameRef] === false}
                                  onClick={() =>
                                    void handleCopyShotMedia(frameRef, `${shot.id}:ffout`)
                                  }
                                >
                                  {copiedKey === `${shot.id}:ffout` ? "已复制" : "复制"}
                                </button>
                                <button
                                  type="button"
                                  className="text-button"
                                  onClick={() => void handleRevealShotMedia(frameRef)}
                                >
                                  打开
                                </button>
                              </span>
                            )}
                          </div>
                          {frameRef ? (
                            <div className="shot-ff-preview">
                              <Asset
                                project={project}
                                document={detail.documentPath}
                                reference={frameRef}
                                refreshKey={effectiveRefreshKey}
                                hero
                                compact
                                hideAvailableState
                                onAvailability={(ok) =>
                                  setRefAvailability((prev) =>
                                    prev[frameRef] === ok
                                      ? prev
                                      : { ...prev, [frameRef]: ok },
                                  )
                                }
                              />
                            </div>
                          ) : (
                            <div className="media-placeholder shot-video-placeholder">
                              未指定首帧路径
                            </div>
                          )}
                        </div>

                        <div className="shot-prompt-box">
                          <div className="slot-label">
                            首帧提示词（{(shot.firstFramePrompt ?? "").length} 字）
                            {shot.firstFramePrompt && (
                              <span className="slot-actions">
                                <button
                                  type="button"
                                  className="text-button"
                                  onClick={() =>
                                    void handleCopyPromptText(
                                      shot.firstFramePrompt ?? "",
                                      `${shot.id}:ffprompt`,
                                    )
                                  }
                                >
                                  {copiedKey === `${shot.id}:ffprompt`
                                    ? "已复制"
                                    : "复制提示词"}
                                </button>
                              </span>
                            )}
                          </div>
                          <pre className="prompt-pre shot-prompt-pre">
                            {shot.firstFramePrompt || "暂无首帧提示词"}
                          </pre>
                        </div>
                      </div>
                    </div>
                  ) : (
                  <div className="shot-main-layout">
                    <div className="shot-left-pane">
                      <div className="shot-refs-section">
                        <div className="slot-label">
                          参考图片（{shot.imageRefs.length || (frameRef ? 1 : 0)}）
                          {(shot.imageRefs.length || frameRef) && (
                            <span className="slot-actions">
                              <button
                                type="button"
                                className="text-button"
                                onClick={() =>
                                  void handleCopyShotMediaBatch(
                                    shot.imageRefs.length
                                      ? shot.imageRefs
                                      : frameRef
                                        ? [frameRef]
                                        : [],
                                    `${shot.id}:vbatch`,
                                  )
                                }
                              >
                                {copiedKey.startsWith(`${shot.id}:vbatch:`)
                                  ? `已复制 ${copiedKey.split(":").pop()} 张`
                                  : "全部复制"}
                              </button>
                            </span>
                          )}
                        </div>
                        <div className="shot-ref-grid">
                          {(shot.imageRefs.length
                            ? shot.imageRefs
                            : frameRef
                              ? [frameRef]
                              : []
                          ).map((refPath, idx) => {
                            const exists = refAvailability[refPath] !== false;
                            const copyKey = `${shot.id}:img:${idx}`;
                            const fileName = refPath.replace(/.*[/\\]/, "");
                            return (
                              <div key={refPath} className="shot-ref-card">
                                <div className="shot-ref-tag">
                                  <span>{idx === 0 ? "图1 · 首帧" : `图${idx + 1}`}</span>
                                  <span className="shot-ref-name" title={refPath}>
                                    {fileName}
                                  </span>
                                </div>
                                <div className="shot-ref-thumb">
                                  <Asset
                                    project={project}
                                    document={detail.documentPath}
                                    reference={refPath}
                                    refreshKey={effectiveRefreshKey}
                                    hero
                                    compact
                                    hideAvailableState
                                    onAvailability={(ok) =>
                                      setRefAvailability((prev) =>
                                        prev[refPath] === ok
                                          ? prev
                                          : { ...prev, [refPath]: ok },
                                      )
                                    }
                                  />
                                </div>
                                <div className="shot-ref-actions">
                                  <button
                                    type="button"
                                    onClick={() => void handleReplaceShotMedia(refPath, false)}
                                  >
                                    {exists ? "替换" : "上传"}
                                  </button>
                                  <button
                                    type="button"
                                    disabled={!exists}
                                    onClick={() => void handleCopyShotMedia(refPath, copyKey)}
                                  >
                                    {copiedKey === copyKey ? "已复制" : "复制"}
                                  </button>
                                  <button
                                    type="button"
                                    onClick={() => void handleRevealShotMedia(refPath)}
                                  >
                                    打开
                                  </button>
                                </div>
                              </div>
                            );
                          })}
                        </div>
                      </div>

                      {shot.audioRefs.length > 0 && (
                        <div className="shot-refs-section">
                          <div className="slot-label">
                            参考音色（{shot.audioRefs.length}）
                          </div>
                          <div className="shot-audio-list">
                            {shot.audioRefs.map((audioPath, idx) => {
                              const copyKey = `${shot.id}:aud:${idx}`;
                              const fileName = audioPath.replace(/.*[/\\]/, "");
                              return (
                                <div key={audioPath} className="shot-audio-row">
                                  <span className="shot-audio-label">
                                    音频{idx + 1}
                                  </span>
                                  <span className="shot-audio-name" title={audioPath}>
                                    {fileName}
                                  </span>
                                  <div className="shot-audio-player">
                                    <Asset
                                      project={project}
                                      document={detail.documentPath}
                                      reference={audioPath}
                                      refreshKey={effectiveRefreshKey}
                                      compact
                                    />
                                  </div>
                                  <div className="shot-audio-actions">
                                    <button
                                      type="button"
                                      onClick={() => void handleCopyShotMedia(audioPath, copyKey)}
                                    >
                                      {copiedKey === copyKey ? "已复制" : "复制"}
                                    </button>
                                    <button
                                      type="button"
                                      onClick={() => void handleRevealShotMedia(audioPath)}
                                    >
                                      打开
                                    </button>
                                  </div>
                                </div>
                              );
                            })}
                          </div>
                        </div>
                      )}
                    </div>

                    <div className="shot-right-pane">
                      <div className="shot-media-slot shot-video-slot">
                        <div className="slot-label">
                          当前选中视频
                          <span className="slot-actions">
                            <button
                              type="button"
                              className="text-button"
                              disabled={isBusy}
                              onClick={() => void handleUploadShotVideo(shot)}
                            >
                              上传
                            </button>
                            {shot.selectedVideo && (
                              <>
                                <button
                                  type="button"
                                  className="text-button"
                                  onClick={() =>
                                    setPlayerTarget({
                                      reference: shot.selectedVideo!,
                                      title: `${shot.id} · ${shot.title}`,
                                    })
                                  }
                                >
                                  放大播放
                                </button>
                                <button
                                  type="button"
                                  className="text-button"
                                  onClick={() => setTrimRef(shot.selectedVideo!)}
                                >
                                  裁切
                                </button>
                              </>
                            )}
                          </span>
                        </div>
                        {shot.selectedVideo ? (
                          <Asset
                            project={project}
                            document={detail.documentPath}
                            reference={shot.selectedVideo}
                            refreshKey={effectiveRefreshKey}
                            hero
                            hideAvailableState
                          />
                        ) : (
                          <div className="media-placeholder shot-video-placeholder">
                            尚未选中视频
                          </div>
                        )}
                      </div>
                      <div className="shot-prompt-box">
                        <div className="slot-label">
                          视频提示词（{shot.prompt.length} 字）
                          {shot.prompt && (
                            <span className="slot-actions">
                              <button
                                type="button"
                                className="text-button"
                                onClick={() =>
                                  void handleCopyPromptText(
                                    shot.prompt,
                                    `${shot.id}:prompt`,
                                  )
                                }
                              >
                                {copiedKey === `${shot.id}:prompt`
                                  ? "已复制"
                                  : "复制提示词"}
                              </button>
                            </span>
                          )}
                        </div>
                        <pre className="prompt-pre shot-prompt-pre">
                          {shot.prompt || "暂无提示词"}
                        </pre>
                      </div>
                    </div>
                  </div>
                  )}
                </article>
              );
            })
          )}
        </div>
      )}

      {subTab === "script" && (
        <div className="script-pane">
          <div className="script-pane-bar">
            <span className="muted">
              本集剧本（保存时自动检查外部修改）
            </span>
            <div className="inline-actions">
              {scriptEditing ? (
                <>
                  <button
                    type="button"
                    onClick={() => {
                      setScriptDraft(detail.scriptText);
                      setScriptEditing(false);
                    }}
                  >
                    取消
                  </button>
                  <button
                    type="button"
                    className="primary-button"
                    onClick={() => void saveScript()}
                  >
                    保存
                  </button>
                </>
              ) : (
                <button type="button" onClick={() => setScriptEditing(true)}>
                  编辑剧本
                </button>
              )}
            </div>
          </div>
          {scriptEditing ? (
            <textarea
              className="code-editor-area"
              value={scriptDraft}
              onChange={(e) => setScriptDraft(e.target.value)}
            />
          ) : (
            <div className="script-preview-box">
              <Preview text={detail.scriptText} />
            </div>
          )}
        </div>
      )}

      {subTab === "files" && (
        <div className="files-pane">
          <div className="mode-switch">
            {FOLDERS.map((folder) => (
              <button
                key={folder}
                type="button"
                aria-pressed={activeFolder === folder}
                onClick={() => setActiveFolder(folder)}
              >
                {folder} ({(detail.files[folder] ?? []).length})
              </button>
            ))}
          </div>
          {!(detail.files[activeFolder] ?? []).length ? (
            <div className="empty-panel">
              <p className="muted">「{activeFolder}」中暂无文件。</p>
            </div>
          ) : (
            <div className="shared-asset-grid">
              {(detail.files[activeFolder] ?? []).map((file) =>
                file.kind === "image" || file.kind === "audio" || file.kind === "video" ? (
                  <Asset
                    key={file.relativePath}
                    project={project}
                    document={detail.documentPath}
                    reference={file.relativePath}
                    refreshKey={refreshKey}
                    hero
                  />
                ) : (
                  <article key={file.relativePath} className="asset-card">
                    <div className="asset-name">{file.name}</div>
                    <div className="asset-path">
                      {file.relativePath} · {formatBytes(file.size)}
                    </div>
                  </article>
                ),
              )}
            </div>
          )}
        </div>
      )}

      {subTab === "finals" && (
        <div className="finals-pane">
          {!manifest.finals.length ? (
            <div className="empty-panel">
              <p className="muted">
                尚未合并成片。请先在审片台为各镜选中视频，然后点击「合并成片」。
              </p>
            </div>
          ) : (
            <div className="finals-grid">
              {[...manifest.finals].reverse().map((item) => (
                <article key={item.file} className="final-card">
                  <header className="shot-card-head">
                    <div>
                      <strong>
                        v{String(item.version).padStart(2, "0")} · {item.file}
                      </strong>
                      {item.note && <span className="muted"> — {item.note}</span>}
                    </div>
                    <small className="muted">
                      {new Date(item.createdAt).toLocaleString("zh-CN")}
                    </small>
                  </header>
                  <Asset
                    project={project}
                    document={detail.documentPath}
                    reference={item.file}
                    refreshKey={refreshKey}
                    hero
                  />
                </article>
              ))}
            </div>
          )}
        </div>
      )}

      {activeHistoryShot && (
        <div
          className="modal-backdrop history-modal-backdrop"
          role="dialog"
          aria-modal="true"
          aria-labelledby="history-modal-title"
          onClick={(event) => {
            if (event.target === event.currentTarget) {
              setExpandedShot(null);
            }
          }}
        >
          <div className="modal history-modal">
            <header className="modal-head">
              <div>
                <h3 id="history-modal-title">
                  {activeHistoryShot.id} · {activeHistoryShot.title} — 历史版本（{activeHistoryList.length}）
                </h3>
                <p className="muted">
                  点击左侧版本在右侧预览与播放，支持设为当前、裁切或删除。
                </p>
              </div>
              <button
                type="button"
                aria-label="关闭历史版本弹框"
                onClick={() => setExpandedShot(null)}
              >
                关闭
              </button>
            </header>

            {!activeHistoryList.length ? (
              <div className="history-modal-empty">
                <p className="muted">该分镜暂无生成历史记录。</p>
              </div>
            ) : (
              <div className="history-modal-body">
                <div className="history-modal-list" role="listbox" aria-label="历史版本列表">
                  {activeHistoryList.map((rec) => {
                    const isSelected =
                      Boolean(rec.localFile) &&
                      activeHistoryShot.selectedVideo === rec.localFile;
                    const isPreviewing = activeHistoryRecord?.taskId === rec.taskId;
                    const isBusy = busyShotId === activeHistoryShot.id;
                    const terminal = isTerminal(rec.status);
                    return (
                      <article
                        key={rec.taskId}
                        role="option"
                        aria-selected={isPreviewing}
                        tabIndex={0}
                        className={`history-item-card${isPreviewing ? " is-previewing" : ""}${isSelected ? " is-selected-row" : ""}`}
                        onClick={() => setHistoryPreviewTaskId(rec.taskId)}
                        onKeyDown={(event) => {
                          if (event.key === "Enter" || event.key === " ") {
                            event.preventDefault();
                            setHistoryPreviewTaskId(rec.taskId);
                          }
                        }}
                      >
                        <div className="history-item-head">
                          <div className="history-item-badges">
                            <span className={`pill tier-${rec.tier ?? "manual"}`}>
                              {ui.labels.tier(rec.tier)}
                            </span>
                            <span className={`pill status-${rec.status.toLowerCase()}`}>
                              {ui.generation.status(rec.status)}
                            </span>
                            {isSelected && <span className="pill ok">当前</span>}
                          </div>
                          <small className="muted">
                            {new Date(rec.createdAt).toLocaleString("zh-CN")}
                          </small>
                        </div>

                        <div className="history-item-meta">
                          <span>
                            {rec.resolution} · {ui.generation.durationLabel(rec.duration)}
                          </span>
                          <span className="muted">
                            {ui.labels.platform(rec.platform)} / {rec.model || "工作流"}
                          </span>
                        </div>

                        {rec.localFile && (
                          <code className="history-item-file">{rec.localFile}</code>
                        )}
                        {rec.error && (
                          <div className="warning-text">{rec.error}</div>
                        )}

                        <div
                          className="inline-actions history-item-actions"
                          onClick={(event) => event.stopPropagation()}
                        >
                          {rec.localFile && (
                            <>
                              <button
                                type="button"
                                className={isSelected ? "primary-button" : ""}
                                disabled={isBusy || isSelected}
                                onClick={() => void selectVersion(activeHistoryShot, rec)}
                              >
                                {isSelected ? "当前" : "设为当前"}
                              </button>
                              <button
                                type="button"
                                onClick={() => setTrimRef(rec.localFile!)}
                              >
                                裁切
                              </button>
                            </>
                          )}
                          {(!terminal || rec.status === "download_failed") && (
                            <button
                              type="button"
                              onClick={() => void pollOne(rec.taskId)}
                            >
                              {rec.status === "download_failed" ? "重试下载" : "刷新"}
                            </button>
                          )}
                          {terminal && !isSelected && (
                            <button
                              type="button"
                              className="danger-button"
                              disabled={isBusy}
                              onClick={() => void deleteVersion(activeHistoryShot, rec)}
                            >
                              删除
                            </button>
                          )}
                        </div>
                      </article>
                    );
                  })}
                </div>

                <section className="history-modal-preview">
                  {activeHistoryRecord ? (
                    <>
                      <div className="history-preview-head">
                        <div>
                          <strong>
                            {ui.labels.tier(activeHistoryRecord.tier)} · {activeHistoryRecord.resolution} ·{" "}
                            {ui.generation.durationLabel(activeHistoryRecord.duration)}
                          </strong>
                          <small className="muted history-preview-sub">
                            {ui.labels.platform(activeHistoryRecord.platform)} /{" "}
                            {activeHistoryRecord.model || "工作流"} ·{" "}
                            {new Date(activeHistoryRecord.createdAt).toLocaleString("zh-CN")}
                          </small>
                        </div>
                        <div className="inline-actions">
                          {activeHistoryRecord.localFile && (
                            <>
                              <button
                                type="button"
                                onClick={() =>
                                  setPlayerTarget({
                                    reference: activeHistoryRecord.localFile!,
                                    title: `${activeHistoryShot.id} · ${activeHistoryRecord.resolution}`,
                                    generation: {
                                      prompt: activeHistoryRecord.prompt,
                                      duration: activeHistoryRecord.duration,
                                      resolution: activeHistoryRecord.resolution,
                                      seed: activeHistoryRecord.seed,
                                      taskId: activeHistoryRecord.taskId,
                                      createdAt: activeHistoryRecord.createdAt,
                                    },
                                  })
                                }
                              >
                                放大播放
                              </button>
                              <button
                                type="button"
                                className={
                                  activeHistoryShot.selectedVideo === activeHistoryRecord.localFile
                                    ? "primary-button"
                                    : ""
                                }
                                disabled={
                                  busyShotId === activeHistoryShot.id ||
                                  activeHistoryShot.selectedVideo === activeHistoryRecord.localFile
                                }
                                onClick={() =>
                                  void selectVersion(activeHistoryShot, activeHistoryRecord)
                                }
                              >
                                {activeHistoryShot.selectedVideo === activeHistoryRecord.localFile
                                  ? "当前版本"
                                  : "设为当前"}
                              </button>
                              <button
                                type="button"
                                onClick={() => setTrimRef(activeHistoryRecord.localFile!)}
                              >
                                裁切
                              </button>
                            </>
                          )}
                        </div>
                      </div>

                      {activeHistoryRecord.localFile ? (
                        <div className="history-preview-stage">
                          <Asset
                            project={project}
                            document={detail.documentPath}
                            reference={activeHistoryRecord.localFile}
                            refreshKey={effectiveRefreshKey}
                            hero
                            hideAvailableState
                          />
                        </div>
                      ) : (
                        <div className="history-preview-empty">
                          <span className={`pill status-${activeHistoryRecord.status.toLowerCase()}`}>
                            {ui.generation.status(activeHistoryRecord.status)}
                          </span>
                          <p className="muted">
                            {activeHistoryRecord.error || "该版本暂无可预览的本地视频文件。"}
                          </p>
                          {(!isTerminal(activeHistoryRecord.status) ||
                            activeHistoryRecord.status === "download_failed") && (
                            <button
                              type="button"
                              onClick={() => void pollOne(activeHistoryRecord.taskId)}
                            >
                              {activeHistoryRecord.status === "download_failed"
                                ? "重试下载"
                                : "刷新状态"}
                            </button>
                          )}
                        </div>
                      )}

                      <div className="history-preview-meta">
                        <div className="history-preview-facts">
                          {activeHistoryRecord.localFile && (
                            <span>
                              文件：<code>{activeHistoryRecord.localFile}</code>
                            </span>
                          )}
                          {activeHistoryRecord.seed !== null && (
                            <span>Seed：{activeHistoryRecord.seed}</span>
                          )}
                          <span>任务 ID：{activeHistoryRecord.taskId}</span>
                        </div>
                        {activeHistoryRecord.prompt && (
                          <pre className="prompt-pre history-preview-prompt">
                            {activeHistoryRecord.prompt}
                          </pre>
                        )}
                      </div>
                    </>
                  ) : null}
                </section>
              </div>
            )}
          </div>
        </div>
      )}

      {showMergeDialog && (
        <MergeDialog
          project={project}
          episodeDir={detail.dirName}
          documentPath={detail.documentPath}
          manifest={manifest}
          refreshKey={effectiveRefreshKey}
          onClose={() => setShowMergeDialog(false)}
          onMerged={(res) => {
            setShowMergeDialog(false);
            void onReload();
            setSubTab("finals");
            onNotify(`合并完成：${res.file}（共 ${res.clipCount} 个镜头）`);
          }}
        />
      )}

      {manualShot && (
        <ManualGenerateModal
          project={project}
          episodeDir={detail.dirName}
          documentPath={detail.documentPath}
          shot={manualShot}
          settings={settings}
          availableImages={availableImages}
          availableAudios={availableAudios}
          onClose={() => setManualShot(null)}
          onOpenSettings={onOpenSettings}
          onSubmitted={(_taskId, routeName) => {
            setManualShot(null);
            onNotify(`已使用「${routeName}」提交 ${manualShot.id}，正在生成中`);
            void onReload();
          }}
        />
      )}

      {playerTarget && (
        <VideoPlayerModal
          project={project}
          document={detail.documentPath}
          reference={playerTarget.reference}
          title={playerTarget.title}
          expectedKind={playerTarget.expectedKind}
          refreshKey={refreshKey}
          generation={playerTarget.generation}
          onClose={() => setPlayerTarget(null)}
        />
      )}

      {trimRef && (
        <VideoTrimModal
          project={project}
          document={detail.documentPath}
          reference={trimRef}
          refreshKey={refreshKey}
          onClose={() => setTrimRef(null)}
          onSaved={() => {
            setTrimRef(null);
            onNotify("视频裁切已保存");
            void onReload();
          }}
        />
      )}
    </div>
  );
}

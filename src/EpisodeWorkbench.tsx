import { useEffect, useMemo, useState } from "react";
import { api, chooseVideoFile, errorMessage } from "./api";
import { ui } from "./i18n";
import MergeDialog from "./MergeDialog";
import Preview, { Asset } from "./Preview";
import RenderShotModal from "./RenderShotModal";
import VideoPlayerModal from "./VideoPlayerModal";
import VideoTrimModal from "./VideoTrimModal";
import type {
  AssetEntry,
  BlenderConfig,
  CatalogRoute,
  EpisodeDetail,
  Project,
  RenderJobRecord,
  ShotManifest,
} from "./types";

const FOLDERS = ["舞台", "配音", "音轨", "字幕", "脚本", "制作"] as const;

function formatBytes(bytes: number) {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function formatElapsed(ms?: number | null) {
  if (ms === null || ms === undefined) return "—";
  if (ms < 1000) return `${ms}ms`;
  return `${(ms / 1000).toFixed(1)}s`;
}

function isTerminal(status: string) {
  return [
    "completed",
    "success",
    "succeeded",
    "exported",
    "imported",
    "failed",
    "error",
    "cancelled",
    "canceled",
    "download_failed",
  ].includes(status.toLowerCase());
}

export default function EpisodeWorkbench({
  project,
  detail,
  renderJobs,
  assetCatalog,
  blenderConfig,
  routes,
  refreshKey,
  onReload,
  onNotify,
  onError,
  onOpenDoc,
}: {
  project: Project;
  detail: EpisodeDetail;
  renderJobs: RenderJobRecord[];
  assetCatalog: AssetEntry[];
  blenderConfig: BlenderConfig;
  routes: CatalogRoute[];
  refreshKey: number;
  onReload: () => Promise<void>;
  onNotify: (msg: string) => void;
  onError: (msg: string) => void;
  onOpenDoc: (relativePath: string) => void;
}) {
  const { manifest } = detail;
  const [subTab, setSubTab] = useState<"review" | "script" | "files" | "finals">("review");
  const [activeFolder, setActiveFolder] = useState<string>("舞台");
  const [showFixedOverview, setShowFixedOverview] = useState(true);
  const [expandedShot, setExpandedShot] = useState<string | null>(null);
  const [historyPreviewTaskId, setHistoryPreviewTaskId] = useState<string | null>(null);
  const [renderModalShot, setRenderModalShot] = useState<ShotManifest | null>(null);
  const [playerTarget, setPlayerTarget] = useState<{ reference: string; title: string } | null>(null);
  const [trimRef, setTrimRef] = useState<string | null>(null);
  const [scriptEditing, setScriptEditing] = useState(false);
  const [scriptDraft, setScriptDraft] = useState(detail.scriptText);
  const [busyShotId, setBusyShotId] = useState<string | null>(null);
  const [showMergeDialog, setShowMergeDialog] = useState(false);
  const [showAddShot, setShowAddShot] = useState(false);
  const [newShotId, setNewShotId] = useState("");
  const [newShotTitle, setNewShotTitle] = useState("");
  const [newShotScene, setNewShotScene] = useState("");
  const [copiedKey, setCopiedKey] = useState("");

  useEffect(() => {
    if (!scriptEditing) setScriptDraft(detail.scriptText);
  }, [detail.scriptText, scriptEditing]);

  useEffect(() => {
    setScriptEditing(false);
    setExpandedShot(null);
    setHistoryPreviewTaskId(null);
  }, [detail.dirName]);

  useEffect(() => {
    if (!expandedShot || playerTarget || trimRef || showMergeDialog) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") setExpandedShot(null);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [expandedShot, playerTarget, trimRef, showMergeDialog]);

  const assetsById = useMemo(() => {
    const map = new Map<string, AssetEntry>();
    for (const a of assetCatalog) map.set(a.id, a);
    return map;
  }, [assetCatalog]);

  const sceneAssets = useMemo(
    () => assetCatalog.filter((a) => a.type === "scene"),
    [assetCatalog],
  );

  // Deduplicated fixed assets used across this episode (shown once in top panel).
  const episodeAssets = useMemo(() => {
    const typeOrder: Record<string, number> = {
      scene: 0,
      character: 1,
      prop: 2,
      motion: 3,
      texture: 4,
      voice: 5,
    };
    const ids: string[] = [];
    const seen = new Set<string>();
    const push = (id?: string) => {
      const clean = id?.trim();
      if (!clean || seen.has(clean)) return;
      seen.add(clean);
      ids.push(clean);
    };
    for (const id of manifest.stage?.featuredAssetIds ?? []) push(id);
    for (const shot of manifest.shots) {
      push(shot.sceneAssetId);
      for (const m of shot.cast) push(m.assetId);
    }
    const list = ids
      .map((id) => assetsById.get(id))
      .filter((a): a is AssetEntry => Boolean(a));
    list.sort((a, b) => (typeOrder[a.type] ?? 9) - (typeOrder[b.type] ?? 9));
    return list;
  }, [assetsById, manifest.shots, manifest.stage?.featuredAssetIds]);

  const stageFiles = detail.files["舞台"] ?? [];
  const episodeSceneSummary = useMemo(() => {
    const explicit = manifest.stage?.sceneSummary?.trim();
    if (explicit) return explicit;
    const primaryScene = episodeAssets.find((a) => a.type === "scene");
    if (!primaryScene) return "";
    return primaryScene.notes
      ? `${primaryScene.name} — ${primaryScene.notes}`
      : primaryScene.name;
  }, [episodeAssets, manifest.stage?.sceneSummary]);

  const renderRoutes = useMemo(
    () => routes.filter((r) => r.modality === "render"),
    [routes],
  );

  const jobsByShot = useMemo(() => {
    const map: Record<string, RenderJobRecord[]> = {};
    for (const r of renderJobs) (map[r.shotId] ??= []).push(r);
    return map;
  }, [renderJobs]);

  const activeHistoryShot = useMemo(
    () =>
      expandedShot
        ? manifest.shots.find((item) => item.id === expandedShot) ?? null
        : null,
    [expandedShot, manifest.shots],
  );
  const activeHistoryList = useMemo(
    () => (activeHistoryShot ? jobsByShot[activeHistoryShot.id] ?? [] : []),
    [activeHistoryShot, jobsByShot],
  );
  const activeHistoryRecord = useMemo(() => {
    if (!activeHistoryShot || !activeHistoryList.length) return null;
    if (historyPreviewTaskId) {
      const matched = activeHistoryList.find((r) => r.taskId === historyPreviewTaskId);
      if (matched) return matched;
    }
    const selectedRec = activeHistoryList.find(
      (r) => Boolean(r.localFile) && activeHistoryShot.render.selectedVideo === r.localFile,
    );
    if (selectedRec) return selectedRec;
    return (
      activeHistoryList.find((r) => Boolean(r.localFile?.toLowerCase().endsWith(".mp4"))) ??
      activeHistoryList[0]
    );
  }, [activeHistoryShot, activeHistoryList, historyPreviewTaskId]);

  const activeRemoteCount = useMemo(
    () =>
      renderJobs.filter(
        (r) => r.backend === "http_worker" && !isTerminal(r.status),
      ).length,
    [renderJobs],
  );

  useEffect(() => {
    if (activeRemoteCount === 0) return;
    const timer = window.setInterval(() => {
      const pending = renderJobs.filter(
        (r) => r.backend === "http_worker" && !isTerminal(r.status),
      );
      void Promise.allSettled(
        pending.map((r) => api.pollRender(project.handle, r.taskId)),
      ).then(() => onReload());
    }, 4500);
    return () => window.clearInterval(timer);
  }, [activeRemoteCount, onReload, project.handle, renderJobs]);

  const updateShot = async (
    shotId: string,
    patch: Record<string, unknown>,
    message?: string,
  ) => {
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

  const importShotVideo = async (shot: ShotManifest) => {
    const picked = await chooseVideoFile(`导入 ${shot.id} 渲染结果`);
    if (!picked) return;
    setBusyShotId(shot.id);
    try {
      await api.importRenderedVideo(project.handle, detail.dirName, shot.id, picked, "final");
      await onReload();
      onNotify(`已导入 ${shot.id} 视频`);
    } catch (e) {
      onError(errorMessage(e));
    } finally {
      setBusyShotId(null);
    }
  };

  const selectRenderVersion = async (shot: ShotManifest, job: RenderJobRecord) => {
    if (!job.localFile) return;
    const patch: Record<string, unknown> = { selectedVideo: job.localFile };
    if (job.tier === "preview") patch.selectedPreview = job.localFile;
    if (job.tier === "final") patch.selectedFinal = job.localFile;
    await updateShot(shot.id, patch, `已切换 ${shot.id} 当前视频`);
  };

  const deleteRenderVersion = async (shot: ShotManifest, job: RenderJobRecord) => {
    setBusyShotId(shot.id);
    try {
      await api.deleteRenderJob(project.handle, job.document, shot.id, job.taskId);
      await onReload();
      onNotify("已删除渲染记录");
    } catch (e) {
      onError(errorMessage(e));
    } finally {
      setBusyShotId(null);
    }
  };

  const pollOneRender = async (taskId: string) => {
    try {
      await api.pollRender(project.handle, taskId);
      await onReload();
    } catch (e) {
      onError(errorMessage(e));
    }
  };

  const handleAddShot = async (e: React.FormEvent) => {
    e.preventDefault();
    const id = newShotId.trim() || `S${String(manifest.shots.length + 1).padStart(4, "0")}`;
    await updateShot(
      id,
      {
        title: newShotTitle.trim() || id,
        sceneAssetId: newShotScene,
        status: "pending",
      },
      `已添加分镜 ${id}`,
    );
    setShowAddShot(false);
    setNewShotId("");
    setNewShotTitle("");
    setNewShotScene("");
  };

  const saveScript = async () => {
    try {
      await api.save(project.handle, detail.documentPath, scriptDraft, detail.scriptHash);
      setScriptEditing(false);
      await onReload();
      onNotify("剧本已保存");
    } catch (e) {
      onError(errorMessage(e));
    }
  };

  const copyText = (text: string, key: string) => {
    void navigator.clipboard.writeText(text).then(
      () => {
        setCopiedKey(key);
        window.setTimeout(() => setCopiedKey((p) => (p === key ? "" : p)), 1500);
      },
      (e) => onError(errorMessage(e)),
    );
  };

  const mergeableCount = manifest.shots.filter(
    (s) => s.status !== "discarded" && s.render.selectedVideo,
  ).length;
  const totalLines = manifest.shots.reduce((acc, s) => acc + s.lines.length, 0);
  const readyLines = manifest.shots.reduce(
    (acc, s) => acc + s.lines.filter((l) => Boolean(l.audioFile)).length,
    0,
  );
  const epFullDir = `${project.root.replace(/[\\/]+$/, "")}\\episodes\\${detail.dirName}`;
  const stageFullDir = `${epFullDir}\\舞台`;

  const openStageEntry = () => {
    void api
      .openMedia(project.handle, detail.documentPath, detail.stageEntryPath)
      .catch((e) => onError(errorMessage(e)));
  };

  const openStageDir = () => {
    void api
      .openDirectory(stageFullDir)
      .catch(() => api.openDirectory(epFullDir))
      .catch((e) => onError(errorMessage(e)));
  };

  return (
    <div className="episode-workbench">
      <header className="episode-header">
        <div>
          <div className="episode-title-row">
            <h2>
              第 {manifest.episodeId} 集 · {manifest.title}
            </h2>
            {activeRemoteCount > 0 && (
              <span className="pill status-running">
                云端渲染中 {activeRemoteCount}
              </span>
            )}
          </div>
          <p className="muted">
            分镜 {manifest.shots.length} · 对白 {totalLines} 句
            {readyLines > 0 ? `（已配音 ${readyLines} 句）` : ""} · 已选视频 {mergeableCount} · 舞台脚本{" "}
            {detail.stageEntryExists ? "已就绪" : "待生成"}
          </p>
        </div>

        <div className="inline-actions">
          {detail.stageEntryExists && (
            <button type="button" onClick={openStageEntry}>
              浏览器预览舞台
            </button>
          )}
          <button type="button" onClick={() => setShowAddShot((v) => !v)}>
            + 新增分镜
          </button>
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

      {showAddShot && (
        <form className="inline-box add-shot-box" onSubmit={(e) => void handleAddShot(e)}>
          <input
            value={newShotId}
            placeholder={`镜号（默认 S${String(manifest.shots.length + 1).padStart(4, "0")}）`}
            onChange={(e) => setNewShotId(e.target.value)}
          />
          <input
            value={newShotTitle}
            placeholder="镜头标题"
            onChange={(e) => setNewShotTitle(e.target.value)}
          />
          <select value={newShotScene} onChange={(e) => setNewShotScene(e.target.value)}>
            <option value="">选择场景母版（可选）</option>
            {sceneAssets.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name} ({a.id})
              </option>
            ))}
          </select>
          <button type="submit" className="primary-button">
            添加
          </button>
          <button type="button" onClick={() => setShowAddShot(false)}>
            取消
          </button>
        </form>
      )}

      <div className="episode-subtabs">
        <div className="mode-switch" role="tablist">
          <button
            type="button"
            role="tab"
            aria-selected={subTab === "review"}
            aria-pressed={subTab === "review"}
            onClick={() => setSubTab("review")}
          >
            分镜台 ({manifest.shots.length})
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
      </div>

      {subTab === "review" && (
        <div className="episode-split-view">
          {/* Top section: Episode-wide fixed assets, scene description & Three.js stage bundle */}
          <section className="episode-fixed-panel">
            <header className="episode-fixed-head">
              <div className="episode-fixed-title">
                <strong>本集固定设定 · 舞台与资产</strong>
                <span
                  className={`pill ${detail.stageEntryExists ? "status-completed" : "status-pending"}`}
                >
                  {detail.stageEntryPath} · {detail.stageEntryExists ? "已就绪" : "待生成"}
                </span>
                <span className="muted">
                  出场资产 {episodeAssets.length} 项 · 舞台文件 {stageFiles.length} 个
                </span>
              </div>
              <div className="inline-actions">
                <button
                  type="button"
                  disabled={!detail.stageEntryExists}
                  onClick={openStageEntry}
                >
                  预览舞台 HTML
                </button>
                <button type="button" onClick={openStageDir}>
                  打开舞台目录
                </button>
                <button
                  type="button"
                  onClick={() => setShowFixedOverview((v) => !v)}
                >
                  {showFixedOverview ? "收起" : "展开"}
                </button>
              </div>
            </header>

            {showFixedOverview && (
              <div className="episode-fixed-body">
                {(episodeSceneSummary || stageFiles.length > 0) && (
                  <div className="episode-stage-meta">
                    {episodeSceneSummary && (
                      <p className="episode-scene-desc">{episodeSceneSummary}</p>
                    )}
                    {stageFiles.length > 0 && (
                      <div className="episode-stage-files">
                        <span className="muted">舞台脚本：</span>
                        {stageFiles.map((f) => (
                          <button
                            key={f.relativePath}
                            type="button"
                            className="stage-file-chip"
                            title={f.relativePath}
                            onClick={() => {
                              if (f.name.toLowerCase().endsWith(".html")) {
                                void api
                                  .openMedia(project.handle, detail.documentPath, f.relativePath)
                                  .catch((e) => onError(errorMessage(e)));
                              } else {
                                void api
                                  .revealProjectMedia(
                                    project.handle,
                                    detail.documentPath,
                                    f.relativePath,
                                  )
                                  .catch((e) => onError(errorMessage(e)));
                              }
                            }}
                          >
                            {f.name}
                          </button>
                        ))}
                      </div>
                    )}
                  </div>
                )}

                {episodeAssets.length === 0 ? (
                  <p className="muted" style={{ margin: 0 }}>
                    本集尚未关联场景或 3D 资产。
                  </p>
                ) : (
                  <div className="episode-asset-strip">
                    {episodeAssets.map((asset) => {
                      const thumbRef = asset.thumbnail || asset.turnaround;
                      const revealRef = asset.file || asset.turnaround;
                      const hasModel = Boolean(asset.file);
                      return (
                        <article key={asset.id} className="episode-asset-tile">
                          <div className="episode-asset-tile-head">
                            <span className="episode-asset-type">
                              {ui.labels.assetType(asset.type)}
                            </span>
                            <span
                              className={`episode-asset-badge ${hasModel ? "is-3d" : ""}`}
                            >
                              {hasModel
                                ? (asset.format || "3D").toUpperCase()
                                : asset.type === "character"
                                  ? "3视图"
                                  : "参考图"}
                            </span>
                          </div>
                          <div className="episode-asset-tile-name" title={asset.name}>
                            {asset.name}
                          </div>
                          <div className="episode-asset-tile-media">
                            {thumbRef ? (
                              <Asset
                                project={project}
                                document=""
                                reference={thumbRef}
                                refreshKey={refreshKey}
                                hero
                                compact
                                hideAvailableState
                              />
                            ) : (
                              <div className="media-placeholder">
                                <strong>.{(asset.format || "3D").toUpperCase()}</strong>
                              </div>
                            )}
                          </div>
                          {revealRef && (
                            <div className="shot-ref-actions">
                              {asset.file && (
                                <button
                                  type="button"
                                  onClick={() =>
                                    void api
                                      .openInBlender(project.handle, "", asset.file)
                                      .catch((e) => onError(errorMessage(e)))
                                  }
                                >
                                  Blender
                                </button>
                              )}
                              <button
                                type="button"
                                onClick={() =>
                                  void api
                                    .revealSharedAsset(project.handle, revealRef)
                                    .catch((e) => onError(errorMessage(e)))
                                }
                              >
                                打开
                              </button>
                            </div>
                          )}
                        </article>
                      );
                    })}
                  </div>
                )}
              </div>
            )}
          </section>

          {/* Bottom section: Per-shot video segments (Left description + Right video preview) */}
          <div className="shot-review-list">
            {!manifest.shots.length ? (
              <div className="empty-panel">
                <p className="muted">
                  本集暂无分镜视频段。可点击「+ 新增分镜」添加，或让 Codex / 反重力 通过 `drama-craft-cli shot upsert` 写入。
                </p>
              </div>
            ) : (
              manifest.shots.map((shot) => {
                const history = jobsByShot[shot.id] ?? [];
                const isBusy = busyShotId === shot.id;
                const sceneAsset = assetsById.get(shot.sceneAssetId);
                const specPreview = JSON.stringify(
                  {
                    scene: shot.sceneAssetId || null,
                    camera: shot.camera,
                    cast: shot.cast,
                    customScript: shot.customScript ?? null,
                  },
                  null,
                  2,
                );

                return (
                  <article key={shot.id} className="shot-review-card">
                    <header className="shot-card-head">
                      <div className="shot-card-title">
                        <strong>{shot.id}</strong>
                        <span>{shot.title || "未命名镜头"}</span>
                        <span className="pill">
                          {shot.timing.durationSec.toFixed(2)}s · {shot.timing.frameEnd}f @{shot.timing.fps}fps
                        </span>
                      </div>
                      <div className="inline-actions">
                        <button
                          type="button"
                          disabled={isBusy}
                          className={shot.reviewStatus === "approved" ? "primary-button" : ""}
                          onClick={() => void updateShot(shot.id, { reviewStatus: "approved" })}
                        >
                          通过
                        </button>
                        <button
                          type="button"
                          disabled={isBusy}
                          className={shot.reviewStatus === "rejected" ? "danger-button" : ""}
                          onClick={() => void updateShot(shot.id, { reviewStatus: "rejected" })}
                        >
                          需修改
                        </button>
                        <button
                          type="button"
                          disabled={isBusy}
                          onClick={() => setRenderModalShot(shot)}
                        >
                          装配 / 渲染
                        </button>
                        <button
                          type="button"
                          disabled={isBusy}
                          onClick={() => void importShotVideo(shot)}
                        >
                          上传视频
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

                    {/* Left: Shot description & dialogue | Right: Generated video preview */}
                    <div className="shot-main-layout">
                      <div className="shot-left-pane">
                        {(sceneAsset || shot.cast.length > 0) && (
                          <div className="shot-cast-chips">
                            {sceneAsset && (
                              <span className="shot-cast-chip is-scene">
                                场景 · {sceneAsset.name}
                              </span>
                            )}
                            {shot.cast.map((member, idx) => {
                              const asset = assetsById.get(member.assetId);
                              return (
                                <span
                                  key={`${member.assetId}:${idx}`}
                                  className="shot-cast-chip"
                                  title={member.slot || undefined}
                                >
                                  {asset?.name || member.assetId}
                                </span>
                              );
                            })}
                          </div>
                        )}

                        {shot.summary && (
                          <div className="shot-desc-block">
                            <div className="slot-label">画面与动作描述</div>
                            <p className="shot-desc-text">{shot.summary}</p>
                          </div>
                        )}

                        <div className="shot-refs-section shot-dialogue-section">
                          <div className="slot-label">
                            对白（{shot.lines.length} 句）
                          </div>
                          {shot.lines.length === 0 ? (
                            <p className="muted" style={{ margin: 0 }}>
                              本镜无对白。
                            </p>
                          ) : (
                            <div className="shot-dialogue-list">
                              {shot.lines.map((line) => (
                                <div key={line.lineId} className="shot-dialogue-item">
                                  <div className="shot-dialogue-head">
                                    <span className="shot-dialogue-speaker">
                                      {line.lineId} · {line.speaker || line.characterId}
                                    </span>
                                    {line.emotion && (
                                      <span className="shot-dialogue-tag">{line.emotion}</span>
                                    )}
                                    {line.durationSec ? (
                                      <span className="shot-dialogue-dur">
                                        {line.durationSec.toFixed(2)}s
                                      </span>
                                    ) : null}
                                  </div>
                                  <p className="shot-dialogue-text">{line.text}</p>
                                  {line.audioFile && (
                                    <div className="shot-audio-player">
                                      <Asset
                                        project={project}
                                        document={detail.documentPath}
                                        reference={line.audioFile}
                                        refreshKey={refreshKey}
                                        compact
                                      />
                                    </div>
                                  )}
                                </div>
                              ))}
                            </div>
                          )}
                        </div>

                        <details className="shot-tech-details">
                          <summary>
                            <span>技术参数 / 机位 JSON</span>
                            <span
                              className="slot-actions"
                              onClick={(e) => e.stopPropagation()}
                            >
                              {shot.customScript && (
                                <button
                                  type="button"
                                  className="text-button"
                                  onClick={() =>
                                    onOpenDoc(
                                      shot.customScript!.includes("/")
                                        ? shot.customScript!
                                        : `episodes/${detail.dirName}/${shot.customScript!}`,
                                    )
                                  }
                                >
                                  编辑脚本
                                </button>
                              )}
                              <button
                                type="button"
                                className="text-button"
                                onClick={() => copyText(specPreview, `${shot.id}:spec`)}
                              >
                                {copiedKey === `${shot.id}:spec` ? "已复制" : "复制 JSON"}
                              </button>
                            </span>
                          </summary>
                          <pre className="prompt-pre shot-prompt-pre">{specPreview}</pre>
                        </details>
                      </div>

                      <div className="shot-right-pane">
                        <div className="shot-media-slot shot-video-slot">
                          <div className="slot-label">
                            视频预览
                            {shot.render.selectedVideo && (
                              <span className="slot-actions">
                                <button
                                  type="button"
                                  className="text-button"
                                  onClick={() =>
                                    setPlayerTarget({
                                      reference: shot.render.selectedVideo!,
                                      title: `${shot.id} · ${shot.title}`,
                                    })
                                  }
                                >
                                  放大播放
                                </button>
                                <button
                                  type="button"
                                  className="text-button"
                                  onClick={() => setTrimRef(shot.render.selectedVideo!)}
                                >
                                  裁切
                                </button>
                              </span>
                            )}
                          </div>
                          {shot.render.selectedVideo ? (
                            <Asset
                              project={project}
                              document={detail.documentPath}
                              reference={shot.render.selectedVideo}
                              refreshKey={refreshKey}
                              hero
                              hideAvailableState
                            />
                          ) : (
                            <div className="media-placeholder shot-video-placeholder">
                              <strong>尚未生成视频</strong>
                              <span className="muted">
                                由舞台脚本渲染输出，或点击上方「上传视频」导入
                              </span>
                            </div>
                          )}
                        </div>
                      </div>
                    </div>
                  </article>
                );
              })
            )}
          </div>
        </div>
      )}

      {subTab === "script" && (
        <div className="script-pane">
          <div className="script-pane-bar">
            <span className="muted">本集剧本（保存时自动检查外部修改）</span>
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
              <p className="muted">尚未合成成片。请先为各镜选中或导入视频，然后点击「合并成片」。</p>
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
                    compact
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
            if (event.target === event.currentTarget) setExpandedShot(null);
          }}
        >
          <div className="modal history-modal">
            <header className="modal-head">
              <div>
                <h3 id="history-modal-title">
                  {activeHistoryShot.id} · {activeHistoryShot.title} — 历史版本（{activeHistoryList.length}）
                </h3>
                <p className="muted">
                  点击左侧版本在右侧预览与播放，支持设为当前、裁切、查看日志或删除。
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
                <p className="muted">该分镜暂无装配/渲染历史记录。</p>
              </div>
            ) : (
              <div className="history-modal-body">
                <div className="history-modal-list" role="listbox" aria-label="历史版本列表">
                  {activeHistoryList.map((job) => {
                    const isSelected =
                      Boolean(job.localFile) &&
                      activeHistoryShot.render.selectedVideo === job.localFile;
                    const isVideo = Boolean(job.localFile?.toLowerCase().endsWith(".mp4"));
                    const isPreviewing = activeHistoryRecord?.taskId === job.taskId;
                    const isBusy = busyShotId === activeHistoryShot.id;
                    const terminal = isTerminal(job.status);
                    return (
                      <article
                        key={job.taskId}
                        role="option"
                        aria-selected={isPreviewing}
                        tabIndex={0}
                        className={`history-item-card${isPreviewing ? " is-previewing" : ""}${isSelected ? " is-selected-row" : ""}`}
                        onClick={() => setHistoryPreviewTaskId(job.taskId)}
                        onKeyDown={(event) => {
                          if (event.key === "Enter" || event.key === " ") {
                            event.preventDefault();
                            setHistoryPreviewTaskId(job.taskId);
                          }
                        }}
                      >
                        <div className="history-item-head">
                          <div className="history-item-badges">
                            <span className="pill">{ui.labels.tier(job.tier)}</span>
                            <span className={`pill status-${job.status.toLowerCase()}`}>
                              {ui.labels.jobStatus(job.status)}
                            </span>
                            {isSelected && <span className="pill ok">当前</span>}
                          </div>
                          <small className="muted">
                            {new Date(job.createdAt).toLocaleString("zh-CN")}
                          </small>
                        </div>

                        <div className="history-item-meta">
                          <span>
                            {job.resolution} · {job.samples} smp · {job.frameStart}–{job.frameEnd}f
                          </span>
                          <span className="muted">
                            {ui.labels.backend(job.backend)} / {ui.labels.engine(job.engine)} · {formatElapsed(job.elapsedMs)}
                          </span>
                        </div>

                        {job.localFile && <code className="history-item-file">{job.localFile}</code>}
                        {job.error && <div className="warning-text">{job.error}</div>}

                        <div
                          className="inline-actions history-item-actions"
                          onClick={(event) => event.stopPropagation()}
                        >
                          {isVideo && (
                            <>
                              <button
                                type="button"
                                className={isSelected ? "primary-button" : ""}
                                disabled={isBusy || isSelected}
                                onClick={() => void selectRenderVersion(activeHistoryShot, job)}
                              >
                                {isSelected ? "当前" : "设为当前"}
                              </button>
                              <button
                                type="button"
                                onClick={() => setTrimRef(job.localFile!)}
                              >
                                裁切
                              </button>
                            </>
                          )}
                          {job.backend === "http_worker" &&
                            (!terminal || job.status === "download_failed") && (
                              <button
                                type="button"
                                onClick={() => void pollOneRender(job.taskId)}
                              >
                                {job.status === "download_failed" ? "重试下载" : "刷新"}
                              </button>
                            )}
                          {job.logFile && (
                            <button
                              type="button"
                              onClick={() =>
                                void api
                                  .revealProjectMedia(
                                    project.handle,
                                    detail.documentPath,
                                    job.logFile!,
                                  )
                                  .catch((e) => onError(errorMessage(e)))
                              }
                            >
                              日志
                            </button>
                          )}
                          {terminal && !isSelected && (
                            <button
                              type="button"
                              className="danger-button"
                              disabled={isBusy}
                              onClick={() => void deleteRenderVersion(activeHistoryShot, job)}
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
                            {ui.labels.backend(activeHistoryRecord.backend)} · {activeHistoryRecord.resolution}
                          </strong>
                          <small className="muted history-preview-sub">
                            {ui.labels.engine(activeHistoryRecord.engine)} · {activeHistoryRecord.samples} smp · 耗时 {formatElapsed(activeHistoryRecord.elapsedMs)}
                          </small>
                        </div>
                        <div className="inline-actions">
                          {activeHistoryRecord.localFile?.toLowerCase().endsWith(".mp4") && (
                            <>
                              <button
                                type="button"
                                className={
                                  activeHistoryShot.render.selectedVideo ===
                                  activeHistoryRecord.localFile
                                    ? "primary-button"
                                    : ""
                                }
                                disabled={
                                  busyShotId === activeHistoryShot.id ||
                                  activeHistoryShot.render.selectedVideo ===
                                    activeHistoryRecord.localFile
                                }
                                onClick={() =>
                                  void selectRenderVersion(activeHistoryShot, activeHistoryRecord)
                                }
                              >
                                {activeHistoryShot.render.selectedVideo ===
                                activeHistoryRecord.localFile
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

                      {activeHistoryRecord.localFile?.toLowerCase().endsWith(".mp4") ? (
                        <div className="history-preview-stage">
                          <Asset
                            project={project}
                            document={detail.documentPath}
                            reference={activeHistoryRecord.localFile}
                            refreshKey={refreshKey}
                            hero
                            hideAvailableState
                          />
                        </div>
                      ) : (
                        <div className="history-preview-empty">
                          <span className={`pill status-${activeHistoryRecord.status.toLowerCase()}`}>
                            {ui.labels.jobStatus(activeHistoryRecord.status)}
                          </span>
                          <p className="muted">
                            {activeHistoryRecord.error ||
                              (activeHistoryRecord.localFile
                                ? `产物：${activeHistoryRecord.localFile}`
                                : "该版本暂无可预览的视频文件。")}
                          </p>
                          {activeHistoryRecord.backend === "http_worker" &&
                            (!isTerminal(activeHistoryRecord.status) ||
                              activeHistoryRecord.status === "download_failed") && (
                              <button
                                type="button"
                                onClick={() => void pollOneRender(activeHistoryRecord.taskId)}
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
                          <span>任务 ID：{activeHistoryRecord.taskId}</span>
                          {activeHistoryRecord.blenderVersion && (
                            <span>Blender：{activeHistoryRecord.blenderVersion}</span>
                          )}
                        </div>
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
          refreshKey={refreshKey}
          onClose={() => setShowMergeDialog(false)}
          onMerged={(res) => {
            setShowMergeDialog(false);
            void onReload();
            setSubTab("finals");
            onNotify(`成片合并完成：${res.file}（共 ${res.clipCount} 镜）`);
          }}
        />
      )}

      {renderModalShot && (
        <RenderShotModal
          project={project}
          episodeDir={detail.dirName}
          shot={renderModalShot}
          blenderConfig={blenderConfig}
          renderRoutes={renderRoutes}
          onClose={() => setRenderModalShot(null)}
          onDone={(res) => {
            setRenderModalShot(null);
            if (res.bundle) {
              onNotify(`渲染包已就绪：${res.bundle.archiveRel || res.bundle.bundleDirRel}`);
            } else {
              onNotify(`${renderModalShot.id} 任务状态：${ui.labels.jobStatus(res.record.status)}`);
            }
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
          refreshKey={refreshKey}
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

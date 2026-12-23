import { useEffect, useMemo, useState } from "react";
import { api, chooseAudioFile, chooseVideoFile, errorMessage } from "./api";
import { ui } from "./i18n";
import Preview, { Asset } from "./Preview";
import RenderShotModal from "./RenderShotModal";
import VideoPlayerModal from "./VideoPlayerModal";
import VideoTrimModal from "./VideoTrimModal";
import type {
  AssetEntry,
  BlenderConfig,
  CatalogRoute,
  DialogueLine,
  EpisodeDetail,
  Project,
  RenderJobRecord,
  ShotManifest,
} from "./types";

const FOLDERS = ["配音", "音轨", "字幕", "脚本", "制作"] as const;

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
  const [activeFolder, setActiveFolder] = useState<string>("配音");
  const [expandedShot, setExpandedShot] = useState<string | null>(null);
  const [renderModalShot, setRenderModalShot] = useState<ShotManifest | null>(null);
  const [playerTarget, setPlayerTarget] = useState<{ reference: string; title: string } | null>(null);
  const [trimRef, setTrimRef] = useState<string | null>(null);
  const [scriptEditing, setScriptEditing] = useState(false);
  const [scriptDraft, setScriptDraft] = useState(detail.scriptText);
  const [busyShotId, setBusyShotId] = useState<string | null>(null);
  const [batchTtsBusy, setBatchTtsBusy] = useState(false);
  const [merging, setMerging] = useState(false);
  const [showMergeBox, setShowMergeBox] = useState(false);
  const [mergeNote, setMergeNote] = useState("");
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
  }, [detail.dirName]);

  const assetsById = useMemo(() => {
    const map = new Map<string, AssetEntry>();
    for (const a of assetCatalog) map.set(a.id, a);
    return map;
  }, [assetCatalog]);

  const sceneAssets = useMemo(
    () => assetCatalog.filter((a) => a.type === "scene"),
    [assetCatalog],
  );

  const renderRoutes = useMemo(
    () => routes.filter((r) => r.modality === "render"),
    [routes],
  );

  const jobsByShot = useMemo(() => {
    const map: Record<string, RenderJobRecord[]> = {};
    for (const r of renderJobs) (map[r.shotId] ??= []).push(r);
    return map;
  }, [renderJobs]);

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

  const runEpisodeTts = async () => {
    setBatchTtsBusy(true);
    try {
      const recs = await api.synthesizeEpisodeTts(project.handle, detail.dirName);
      await onReload();
      onNotify(`已完成 ${recs.length} 句配音并自动重算分镜帧数`);
    } catch (e) {
      onError(errorMessage(e));
    } finally {
      setBatchTtsBusy(false);
    }
  };

  const runLineTts = async (shot: ShotManifest, line: DialogueLine, force = false) => {
    setBusyShotId(shot.id);
    try {
      await api.synthesizeShotTts(
        project.handle,
        detail.dirName,
        shot.id,
        line.lineId,
        undefined,
        force,
      );
      await onReload();
      onNotify(`已更新 ${shot.id} · ${line.lineId} 配音与时长`);
    } catch (e) {
      onError(errorMessage(e));
    } finally {
      setBusyShotId(null);
    }
  };

  const importLineAudio = async (shot: ShotManifest, line: DialogueLine) => {
    const picked = await chooseAudioFile(`导入 ${shot.id} · ${line.lineId} 干声`);
    if (!picked) return;
    setBusyShotId(shot.id);
    try {
      await api.importLineAudio(project.handle, detail.dirName, shot.id, line.lineId, picked);
      await onReload();
      onNotify(`已导入 ${line.lineId} 并重算帧数与口型包络`);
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

  const muxShot = async (shot: ShotManifest) => {
    setBusyShotId(shot.id);
    try {
      const out = await api.muxShotDialogue(project.handle, detail.dirName, shot.id);
      await onReload();
      onNotify(`已混音：${out}`);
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

  const runMerge = async () => {
    setMerging(true);
    try {
      const res = await api.mergeEpisode(project.handle, detail.dirName, undefined, mergeNote, true);
      setShowMergeBox(false);
      setMergeNote("");
      await onReload();
      setSubTab("finals");
      onNotify(`成片合并完成：${res.file}（共 ${res.clipCount} 镜）`);
    } catch (e) {
      onError(errorMessage(e));
    } finally {
      setMerging(false);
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
            {activeRemoteCount > 0 && (
              <span className="pill status-running">
                云端渲染中 {activeRemoteCount}
              </span>
            )}
          </div>
          <p className="muted">
            分镜 {manifest.shots.length} · 配音 {readyLines}/{totalLines} 句 · 已选视频 {mergeableCount} · 渲染记录 {detail.totalRenderJobs} 条
          </p>
        </div>

        <div className="inline-actions">
          <button
            type="button"
            disabled={batchTtsBusy || totalLines === 0}
            onClick={() => void runEpisodeTts()}
          >
            {batchTtsBusy ? "配音中…" : `批量配音 (${readyLines}/${totalLines})`}
          </button>
          <button type="button" onClick={() => setShowAddShot((v) => !v)}>
            + 新增分镜
          </button>
          <button
            type="button"
            className="primary-button"
            disabled={merging || mergeableCount === 0}
            onClick={() => setShowMergeBox((v) => !v)}
          >
            {merging ? "合并中…" : `合并成片 (${mergeableCount})`}
          </button>
          <button type="button" onClick={() => void api.openDirectory(epFullDir)}>
            打开目录
          </button>
        </div>
      </header>

      {showMergeBox && (
        <div className="inline-box">
          <input
            value={mergeNote}
            placeholder="成片备注（可选，例如：白模连播 / 云端1080p终版）"
            onChange={(e) => setMergeNote(e.target.value)}
          />
          <button
            type="button"
            className="primary-button"
            disabled={merging}
            onClick={() => void runMerge()}
          >
            确认混音并合并
          </button>
          <button type="button" onClick={() => setShowMergeBox(false)}>
            取消
          </button>
        </div>
      )}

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
        <div className="inline-actions">
          <button
            type="button"
            className="text-button"
            onClick={() => onOpenDoc(`episodes/${detail.dirName}/manifest.json`)}
          >
            编辑分镜 JSON
          </button>
        </div>
      </div>

      {subTab === "review" && (
        <div className="shot-review-list">
          {!manifest.shots.length ? (
            <div className="empty-panel">
              <p className="muted">
                本集暂无分镜。可点击「+ 新增分镜」添加，或让 Codex / 反重力 通过 `drama-craft-cli shot upsert` 写入。
              </p>
            </div>
          ) : (
            manifest.shots.map((shot) => {
              const history = jobsByShot[shot.id] ?? [];
              const isExpanded = expandedShot === shot.id;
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
                <article
                  key={shot.id}
                  className={`shot-review-card review-${shot.reviewStatus}`}
                >
                  <header className="shot-card-head">
                    <div className="shot-card-title">
                      <strong>{shot.id}</strong>
                      <span>{shot.title || "未命名镜头"}</span>
                      <span className="pill">
                        {shot.timing.durationSec.toFixed(2)}s · {shot.timing.frameEnd}f @{shot.timing.fps}fps
                      </span>
                      <span className="pill">
                        {shot.timing.durationMode === "manual" ? "手动时长" : "TTS驱动"}
                      </span>
                      <span className={`pill status-${shot.status}`}>
                        {ui.labels.shotStatus(shot.status)}
                      </span>
                      <span className={`pill review-pill-${shot.reviewStatus}`}>
                        {ui.labels.reviewStatus(shot.reviewStatus)}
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
                        className="primary-button"
                        onClick={() => setRenderModalShot(shot)}
                      >
                        装配 / 渲染
                      </button>
                      <button
                        type="button"
                        disabled={isBusy}
                        onClick={() => void importShotVideo(shot)}
                      >
                        导入视频
                      </button>
                      <button
                        type="button"
                        disabled={isBusy || !shot.render.selectedVideo || shot.lines.every((l) => !l.audioFile)}
                        onClick={() => void muxShot(shot)}
                      >
                        混音
                      </button>
                      <button
                        type="button"
                        onClick={() => setExpandedShot(isExpanded ? null : shot.id)}
                      >
                        历史 ({history.length})
                      </button>
                    </div>
                  </header>

                  {shot.summary && <p className="shot-summary">{shot.summary}</p>}

                  {/* Preserved equal-height left/right storyboard layout */}
                  <div className="shot-main-layout">
                    <div className="shot-left-pane">
                      <div className="shot-refs-section">
                        <div className="slot-label">
                          场景与 3D 资产（{(sceneAsset ? 1 : 0) + shot.cast.length}）
                        </div>
                        <div className="shot-ref-grid">
                          {sceneAsset && (
                            <div className="shot-ref-card">
                              <div className="shot-ref-tag">
                                <span>场景</span>
                                <span className="shot-ref-name" title={sceneAsset.file}>
                                  {sceneAsset.name}
                                </span>
                              </div>
                              <div className="shot-ref-thumb">
                                {sceneAsset.thumbnail ? (
                                  <Asset
                                    project={project}
                                    document=""
                                    reference={sceneAsset.thumbnail}
                                    refreshKey={refreshKey}
                                    hero
                                    compact
                                    hideAvailableState
                                  />
                                ) : (
                                  <div className="media-placeholder">
                                    .{(sceneAsset.format || "BLEND").toUpperCase()}
                                  </div>
                                )}
                              </div>
                              <div className="shot-ref-actions">
                                <button
                                  type="button"
                                  onClick={() =>
                                    void api
                                      .openInBlender(project.handle, "", sceneAsset.file)
                                      .catch((e) => onError(errorMessage(e)))
                                  }
                                >
                                  Blender
                                </button>
                                <button
                                  type="button"
                                  onClick={() =>
                                    void api
                                      .revealSharedAsset(project.handle, sceneAsset.file)
                                      .catch((e) => onError(errorMessage(e)))
                                  }
                                >
                                  打开
                                </button>
                              </div>
                            </div>
                          )}

                          {shot.cast.map((member, idx) => {
                            const asset = assetsById.get(member.assetId);
                            const name = asset?.name || member.assetId;
                            const file = asset?.file;
                            return (
                              <div key={`${member.assetId}:${idx}`} className="shot-ref-card">
                                <div className="shot-ref-tag">
                                  <span>{asset ? ui.labels.assetType(asset.type) : "资产"}</span>
                                  <span className="shot-ref-name" title={file || member.assetId}>
                                    {name}
                                  </span>
                                </div>
                                <div className="shot-ref-thumb">
                                  {asset?.thumbnail ? (
                                    <Asset
                                      project={project}
                                      document=""
                                      reference={asset.thumbnail}
                                      refreshKey={refreshKey}
                                      hero
                                      compact
                                      hideAvailableState
                                    />
                                  ) : (
                                    <div className="media-placeholder">
                                      .{(asset?.format || "3D").toUpperCase()}
                                    </div>
                                  )}
                                </div>
                                {file && (
                                  <div className="shot-ref-actions">
                                    <button
                                      type="button"
                                      onClick={() =>
                                        void api
                                          .openInBlender(project.handle, "", file)
                                          .catch((e) => onError(errorMessage(e)))
                                      }
                                    >
                                      Blender
                                    </button>
                                    <button
                                      type="button"
                                      onClick={() =>
                                        void api
                                          .revealSharedAsset(project.handle, file)
                                          .catch((e) => onError(errorMessage(e)))
                                      }
                                    >
                                      打开
                                    </button>
                                  </div>
                                )}
                              </div>
                            );
                          })}
                          {!sceneAsset && shot.cast.length === 0 && (
                            <div className="media-placeholder">尚未绑定 3D 场景或角色资产</div>
                          )}
                        </div>
                      </div>

                      <div className="shot-refs-section">
                        <div className="slot-label">
                          对白与 TTS 干声（{shot.lines.length} 句）
                        </div>
                        {shot.lines.length === 0 ? (
                          <p className="muted">本镜无对白（可在 manifest.json 中添加 lines）。</p>
                        ) : (
                          <div className="shot-audio-list">
                            {shot.lines.map((line) => (
                              <div key={line.lineId} className="shot-audio-row">
                                <span className="shot-audio-label">
                                  {line.lineId} · {line.speaker || line.characterId}
                                </span>
                                <span className="shot-audio-name" title={line.text}>
                                  {line.text}
                                  {line.durationSec ? ` (${line.durationSec.toFixed(2)}s)` : ""}
                                </span>
                                <div className="shot-audio-player">
                                  {line.audioFile ? (
                                    <Asset
                                      project={project}
                                      document={detail.documentPath}
                                      reference={line.audioFile}
                                      refreshKey={refreshKey}
                                      compact
                                    />
                                  ) : (
                                    <span className="muted">待配音</span>
                                  )}
                                </div>
                                <div className="shot-audio-actions">
                                  <button
                                    type="button"
                                    disabled={isBusy}
                                    onClick={() => void runLineTts(shot, line, Boolean(line.audioFile))}
                                  >
                                    {line.audioFile ? "重配" : "配音"}
                                  </button>
                                  <button
                                    type="button"
                                    disabled={isBusy}
                                    onClick={() => void importLineAudio(shot, line)}
                                  >
                                    导入
                                  </button>
                                </div>
                              </div>
                            ))}
                          </div>
                        )}
                      </div>
                    </div>

                    <div className="shot-right-pane">
                      <div className="shot-media-slot shot-video-slot">
                        <div className="slot-label">
                          当前选中视频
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
                            尚未生成或导入视频
                          </div>
                        )}
                      </div>

                      <div className="shot-prompt-box">
                        <div className="slot-label">
                          机位 / 走位 / 脚本参数（JSON）
                          <span className="slot-actions">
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
                        </div>
                        <pre className="prompt-pre shot-prompt-pre">{specPreview}</pre>
                      </div>
                    </div>
                  </div>

                  {isExpanded && (
                    <div className="shot-history-drawer">
                      {!history.length ? (
                        <p className="muted">该分镜暂无装配/渲染历史。</p>
                      ) : (
                        <table className="history-table">
                          <thead>
                            <tr>
                              <th>方式 / 引擎</th>
                              <th>规格 / 帧范围</th>
                              <th>状态</th>
                              <th>耗时</th>
                              <th>文件 / 错误</th>
                              <th>操作</th>
                            </tr>
                          </thead>
                          <tbody>
                            {history.map((job) => {
                              const isSelected =
                                Boolean(job.localFile) &&
                                shot.render.selectedVideo === job.localFile;
                              const isVideo = Boolean(
                                job.localFile?.toLowerCase().endsWith(".mp4"),
                              );
                              return (
                                <tr key={job.taskId} className={isSelected ? "is-selected-row" : ""}>
                                  <td>
                                    {ui.labels.backend(job.backend)} / {ui.labels.engine(job.engine)}
                                  </td>
                                  <td>
                                    {job.resolution} · {job.samples} smp · {job.frameStart}–{job.frameEnd}f
                                  </td>
                                  <td>
                                    <span className={`pill status-${job.status.toLowerCase()}`}>
                                      {ui.labels.jobStatus(job.status)}
                                    </span>
                                  </td>
                                  <td>{formatElapsed(job.elapsedMs)}</td>
                                  <td>
                                    {job.localFile && <code>{job.localFile}</code>}
                                    {job.error && <div className="warning-text">{job.error}</div>}
                                  </td>
                                  <td>
                                    <div className="inline-actions">
                                      {isVideo && (
                                        <>
                                          <button
                                            type="button"
                                            onClick={() =>
                                              setPlayerTarget({
                                                reference: job.localFile!,
                                                title: `${shot.id} · ${job.resolution}`,
                                              })
                                            }
                                          >
                                            播放
                                          </button>
                                          <button
                                            type="button"
                                            className={isSelected ? "primary-button" : ""}
                                            disabled={isBusy || isSelected}
                                            onClick={() => void selectRenderVersion(shot, job)}
                                          >
                                            {isSelected ? "当前" : "设为当前"}
                                          </button>
                                        </>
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
                                      {isTerminal(job.status) && !isSelected && (
                                        <button
                                          type="button"
                                          className="danger-button"
                                          disabled={isBusy}
                                          onClick={() => void deleteRenderVersion(shot, job)}
                                        >
                                          删除
                                        </button>
                                      )}
                                    </div>
                                  </td>
                                </tr>
                              );
                            })}
                          </tbody>
                        </table>
                      )}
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
                  />
                </article>
              ))}
            </div>
          )}
        </div>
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

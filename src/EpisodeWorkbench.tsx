import { useEffect, useMemo, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, errorMessage } from "./api";
import { ui } from "./i18n";
import ManualGenerateModal from "./ManualGenerateModal";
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
  const [merging, setMerging] = useState(false);
  const [busyShotId, setBusyShotId] = useState<string | null>(null);
  const [showAddShot, setShowAddShot] = useState(false);
  const [newShotId, setNewShotId] = useState("");
  const [newShotTitle, setNewShotTitle] = useState("");
  const [newShotDuration, setNewShotDuration] = useState(10);
  const [newShotPrompt, setNewShotPrompt] = useState("");
  const [mergeNote, setMergeNote] = useState("");
  const [showMergeBox, setShowMergeBox] = useState(false);

  useEffect(() => {
    if (!scriptEditing) {
      setScriptDraft(detail.scriptText);
    }
  }, [detail.scriptText, scriptEditing]);

  useEffect(() => {
    setNoteDrafts({});
    setScriptEditing(false);
    setExpandedShot(null);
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

  const toggleGate = async (gate: "script" | "upscale", approved: boolean) => {
    try {
      await api.setEpisodeApproval(project.handle, detail.dirName, gate, approved);
      await onReload();
      onNotify(
        gate === "script"
          ? approved
            ? "已确认剧本，可开始生成低清视频"
            : "已取消剧本确认"
          : approved
            ? "已确认生成高清，可开始高清生成"
            : "已取消高清确认",
      );
    } catch (e) {
      onError(errorMessage(e));
    }
  };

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

  const runMerge = async () => {
    setMerging(true);
    try {
      const res = await api.mergeEpisode(
        project.handle,
        detail.dirName,
        undefined,
        mergeNote,
      );
      setShowMergeBox(false);
      setMergeNote("");
      await onReload();
      setSubTab("finals");
      onNotify(`合并完成：${res.file}（共 ${res.clipCount} 个镜头）`);
    } catch (e) {
      onError(errorMessage(e));
    } finally {
      setMerging(false);
    }
  };

  const handleAddShot = async (event: React.FormEvent) => {
    event.preventDefault();
    const id = newShotId.trim() || `S${String(manifest.shots.length + 1).padStart(4, "0")}`;
    await updateShot(
      id,
      {
        title: newShotTitle.trim() || id,
        duration: newShotDuration,
        prompt: newShotPrompt.trim(),
        status: "pending",
      },
      `已添加分镜 ${id}`,
    );
    setShowAddShot(false);
    setNewShotId("");
    setNewShotTitle("");
    setNewShotPrompt("");
    setNewShotDuration(10);
  };

  const copyCodexPrompt = (stage: "script" | "draft" | "final") => {
    const text =
      stage === "script"
        ? `请按 AGENTS.md 阶段 2，编写第 ${manifest.episodeId} 集（${manifest.title}）的 剧本.md 与 manifest.json（目录 episodes/${detail.dirName}）。先运行 drama-craft-cli models list 查看可用路由与策略，完成后停在 Gate 1 等我在 DramaCraft 客户端批准剧本。`
        : stage === "draft"
          ? `第 ${manifest.episodeId} 集（${detail.dirName}）已批准 Gate 1。请按 AGENTS.md 阶段 4，使用 drama-craft-cli 跑低清（--tier draft），用 video wait --episode ${manifest.episodeId} --auto-frames 等待并生成联系表，逐镜复核（优先处理我在 reviewNote 中标注的镜头），必要时改提示词或切兜底路由（严格遵守重试上限）。完成后停在 Gate 2 汇报结果等我批准升高清。`
          : `第 ${manifest.episodeId} 集（${detail.dirName}）已批准 Gate 2。请按 AGENTS.md 阶段 5，对通过的镜头提交高清（--tier final），等待完成并复核后，按需裁切并执行 drama-craft-cli video merge --episode ${manifest.episodeId} 生成成片。`;
    void navigator.clipboard.writeText(text).then(
      () => onNotify("已复制指令，可粘贴到 AI 助手执行"),
      (e) => onError(errorMessage(e)),
    );
  };

  const mergeableCount = manifest.shots.filter(
    (s) => s.status !== "discarded" && s.selectedVideo,
  ).length;
  const approvedCount = manifest.shots.filter((s) => s.reviewStatus === "approved").length;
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
            分镜 {manifest.shots.length}（已通过 {approvedCount} / 已选视频 {mergeableCount}）· 本集已生成 {detail.totalJobs} / {policy.maxEpisodeJobs} 次
          </p>
        </div>

        <div className="inline-actions">
          <button type="button" onClick={() => copyCodexPrompt("script")}>
            复制：写分镜
          </button>
          <button type="button" onClick={() => copyCodexPrompt("draft")}>
            复制：生成低清
          </button>
          <button type="button" onClick={() => copyCodexPrompt("final")}>
            复制：高清合片
          </button>
          <button type="button" onClick={() => void api.openDirectory(epFullDir)}>
            打开目录
          </button>
        </div>
      </header>

      <div className="gate-bar">
        <div className={`gate-card${manifest.approvals.script.approved ? " is-approved" : ""}`}>
          <div>
            <strong>剧本确认</strong>
            <div className="muted">
              {manifest.approvals.script.approved
                ? `已确认（${manifest.approvals.script.updatedAt ? new Date(manifest.approvals.script.updatedAt).toLocaleString("zh-CN") : ""}）`
                : policy.requireScriptApproval
                  ? "待确认 · 确认后才会开始自动生成视频"
                  : "待确认（当前未开启生成前确认）"}
            </div>
          </div>
          <button
            type="button"
            className={manifest.approvals.script.approved ? "" : "primary-button"}
            onClick={() => void toggleGate("script", !manifest.approvals.script.approved)}
          >
            {manifest.approvals.script.approved ? "取消确认" : "确认剧本"}
          </button>
        </div>

        <div className={`gate-card${manifest.approvals.upscale.approved ? " is-approved" : ""}`}>
          <div>
            <strong>高清确认</strong>
            <div className="muted">
              {manifest.approvals.upscale.approved
                ? `已确认（${manifest.approvals.upscale.updatedAt ? new Date(manifest.approvals.upscale.updatedAt).toLocaleString("zh-CN") : ""}）`
                : policy.requireUpscaleApproval
                  ? "待确认 · 确认后才会开始自动生成高清"
                  : "待确认（当前未开启生成前确认）"}
            </div>
          </div>
          <button
            type="button"
            className={manifest.approvals.upscale.approved ? "" : "primary-button"}
            onClick={() => void toggleGate("upscale", !manifest.approvals.upscale.approved)}
          >
            {manifest.approvals.upscale.approved ? "取消确认" : "确认生成高清"}
          </button>
        </div>

        <div className="gate-actions">
          <button
            type="button"
            className="primary-button"
            disabled={merging || mergeableCount === 0}
            onClick={() => setShowMergeBox((v) => !v)}
          >
            {merging ? "合并中…" : `合并成片 (${mergeableCount})`}
          </button>
          <button type="button" onClick={() => setShowAddShot((v) => !v)}>
            + 新增分镜
          </button>
        </div>
      </div>

      {showMergeBox && (
        <div className="inline-box">
          <input
            value={mergeNote}
            placeholder="成片版本备注（可选，例如：低清初剪 / 1080p终版）"
            onChange={(e) => setMergeNote(e.target.value)}
          />
          <button
            type="button"
            className="primary-button"
            disabled={merging}
            onClick={() => void runMerge()}
          >
            确认合并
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
          <input
            type="number"
            min={-1}
            max={120}
            value={newShotDuration}
            style={{ width: 90 }}
            onChange={(e) => setNewShotDuration(Number(e.target.value) || 10)}
          />
          <input
            value={newShotPrompt}
            placeholder="视频提示词（可选）"
            style={{ flex: 2 }}
            onChange={(e) => setNewShotPrompt(e.target.value)}
          />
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
                本集还没有分镜。可复制上方「写分镜」指令交给 AI 助手生成，或点击「+ 新增分镜」手动添加。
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
              const isExpanded = expandedShot === shot.id;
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
                        className={shot.reviewStatus === "approved" ? "primary-button" : ""}
                        onClick={() =>
                          void updateShot(shot.id, { reviewStatus: "approved" })
                        }
                      >
                        通过
                      </button>
                      <button
                        type="button"
                        disabled={isBusy}
                        className={shot.reviewStatus === "rejected" ? "danger-button" : ""}
                        onClick={() =>
                          void updateShot(shot.id, { reviewStatus: "rejected" })
                        }
                      >
                        需修改
                      </button>
                      <button
                        type="button"
                        disabled={isBusy}
                        onClick={() => setManualShot(shot)}
                      >
                        手动生成
                      </button>
                      <button
                        type="button"
                        onClick={() => setExpandedShot(isExpanded ? null : shot.id)}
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
                          {shot.selectedVideo && (
                            <span className="slot-actions">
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
                            </span>
                          )}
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

                  {isExpanded && (
                    <div className="shot-history-drawer">
                      {!history.length ? (
                        <p className="muted">该分镜暂无生成历史记录。</p>
                      ) : (
                        <table className="history-table">
                          <thead>
                            <tr>
                              <th>画质 / 分辨率</th>
                              <th>平台 / 模型</th>
                              <th>状态</th>
                              <th>文件 / 错误</th>
                              <th>时间</th>
                              <th>操作</th>
                            </tr>
                          </thead>
                          <tbody>
                            {history.map((rec) => {
                              const isSelected =
                                Boolean(rec.localFile) &&
                                shot.selectedVideo === rec.localFile;
                              const terminal = isTerminal(rec.status);
                              return (
                                <tr key={rec.taskId} className={isSelected ? "is-selected-row" : ""}>
                                  <td>
                                    <span className={`pill tier-${rec.tier ?? "manual"}`}>
                                      {ui.labels.tier(rec.tier)}
                                    </span>{" "}
                                    {rec.resolution} · {ui.generation.durationLabel(rec.duration)}
                                  </td>
                                  <td>
                                    {ui.labels.platform(rec.platform)} / {rec.model || "工作流"}
                                  </td>
                                  <td>
                                    <span className={`pill status-${rec.status.toLowerCase()}`}>
                                      {ui.generation.status(rec.status)}
                                    </span>
                                  </td>
                                  <td>
                                    {rec.localFile && <code>{rec.localFile}</code>}
                                    {rec.error && (
                                      <div className="warning-text">{rec.error}</div>
                                    )}
                                  </td>
                                  <td>
                                    <small className="muted">
                                      {new Date(rec.createdAt).toLocaleString("zh-CN")}
                                    </small>
                                  </td>
                                  <td>
                                    <div className="inline-actions">
                                      {rec.localFile && (
                                        <>
                                          <button
                                            type="button"
                                            onClick={() =>
                                              setPlayerTarget({
                                                reference: rec.localFile!,
                                                title: `${shot.id} · ${rec.resolution}`,
                                                generation: {
                                                  prompt: rec.prompt,
                                                  duration: rec.duration,
                                                  resolution: rec.resolution,
                                                  seed: rec.seed,
                                                  taskId: rec.taskId,
                                                  createdAt: rec.createdAt,
                                                },
                                              })
                                            }
                                          >
                                            播放
                                          </button>
                                          <button
                                            type="button"
                                            className={isSelected ? "primary-button" : ""}
                                            disabled={isBusy || isSelected}
                                            onClick={() => void selectVersion(shot, rec)}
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
                                          onClick={() => void deleteVersion(shot, rec)}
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

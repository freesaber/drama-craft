import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, chooseDirectory, desktop, errorMessage } from "./api";
import { AudioApiDialog, VideoApiDialog } from "./ApiSettingsDialog";
import EpisodeWorkbench from "./EpisodeWorkbench";
import Preview from "./Preview";
import SharedAssetsView from "./SharedAssetsView";
import TasksView from "./TasksView";
import VideoPlayerModal from "./VideoPlayerModal";
import { ui } from "./i18n";
import {
  filterAndSortProjects,
  projectPage,
  projectPageCount,
} from "./projectList";
import type {
  Candidate,
  DocumentEntry,
  EpisodeDetail,
  EpisodeSummary,
  GenerationPolicy,
  GenerationRecord,
  GenerationSettings,
  Project,
  Recent,
  SharedAssetFile,
  Snapshot,
} from "./types";
import {
  DEFAULT_GENERATION_POLICY,
  migrateGenerationSettings,
} from "./videoWorkflows";

type WorkspaceTarget =
  | { kind: "episode"; dirName: string }
  | { kind: "doc"; path: string }
  | { kind: "shared" }
  | { kind: "tasks" };

const EMPTY_SETTINGS: GenerationSettings = {
  schemaVersion: 2,
  providers: [],
  profiles: [],
  activeProfileId: "",
  activeProfileIds: {},
  defaultResolution: "480p横(16:9)",
  policy: DEFAULT_GENERATION_POLICY,
};

function displayPath(raw: string) {
  return raw.replace(/^\\\\\?\\/, "");
}

export default function App() {
  const [recent, setRecent] = useState<Recent[]>([]);
  const [projectSearch, setProjectSearch] = useState("");
  const [currentPage, setCurrentPage] = useState(1);
  const [project, setProject] = useState<Project | null>(null);
  const [documents, setDocuments] = useState<DocumentEntry[]>([]);
  const [episodes, setEpisodes] = useState<EpisodeSummary[]>([]);
  const [sharedAssets, setSharedAssets] = useState<SharedAssetFile[]>([]);
  const [allRecords, setAllRecords] = useState<GenerationRecord[]>([]);
  const [target, setTarget] = useState<WorkspaceTarget>({ kind: "doc", path: "剧本大纲.md" });
  const [episodeDetail, setEpisodeDetail] = useState<EpisodeDetail | null>(null);
  const [episodeRecords, setEpisodeRecords] = useState<GenerationRecord[]>([]);
  const [docSnapshot, setDocSnapshot] = useState<Snapshot | null>(null);
  const [docDraft, setDocDraft] = useState("");
  const [docEditing, setDocEditing] = useState(false);
  const [docConflict, setDocConflict] = useState(false);

  const [generationSettings, setGenerationSettings] =
    useState<GenerationSettings>(EMPTY_SETTINGS);
  const [effectivePolicy, setEffectivePolicy] = useState<GenerationPolicy>(
    DEFAULT_GENERATION_POLICY,
  );
  const [apiDialog, setApiDialog] = useState<"video" | "audio" | null>(null);

  const [createOpen, setCreateOpen] = useState(false);
  const [newName, setNewName] = useState("");
  const [newParent, setNewParent] = useState("");
  const [newVoices, setNewVoices] = useState("");
  const [newChars, setNewChars] = useState("");
  const [defaultVoices, setDefaultVoices] = useState("");

  const [newEpisodeOpen, setNewEpisodeOpen] = useState(false);
  const [newEpId, setNewEpId] = useState("");
  const [newEpTitle, setNewEpTitle] = useState("");

  const [candidates, setCandidates] = useState<{
    root: string;
    list: Candidate[];
  } | null>(null);
  const [renameTarget, setRenameTarget] = useState<{
    item: Recent;
    name: string;
    renameFolder: boolean;
  } | null>(null);
  const [removeTarget, setRemoveTarget] = useState<Recent | null>(null);
  const [globalPlayer, setGlobalPlayer] = useState<GenerationRecord | null>(null);

  const [refreshKey, setRefreshKey] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");

  const fingerprintRef = useRef("");
  const docEditingRef = useRef(false);
  docEditingRef.current = docEditing;
  const docDraftRef = useRef("");
  docDraftRef.current = docDraft;
  const docSnapshotRef = useRef<Snapshot | null>(null);
  docSnapshotRef.current = docSnapshot;
  const targetRef = useRef<WorkspaceTarget>(target);
  targetRef.current = target;

  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(""), 3200);
    return () => window.clearTimeout(timer);
  }, [notice]);

  const loadGlobalState = useCallback(async () => {
    if (!desktop) return;
    const [prefs, gen] = await Promise.all([
      api.preferences(),
      api.generationSettings(),
    ]);
    setRecent(prefs.recent);
    const migrated = migrateGenerationSettings(gen);
    setGenerationSettings(migrated);
    setEffectivePolicy(migrated.policy ?? DEFAULT_GENERATION_POLICY);
  }, []);

  useEffect(() => {
    void loadGlobalState().catch((e) => setError(errorMessage(e)));
  }, [loadGlobalState]);

  const refreshWorkspace = useCallback(
    async (activeProject: Project, bumpMedia = false) => {
      const [scanRes, eps, shared, catalog] = await Promise.all([
        api.scan(activeProject.handle),
        api.listEpisodes(activeProject.handle),
        api.sharedAssets(activeProject.handle),
        api.modelCatalog(activeProject.handle),
      ]);
      setDocuments(scanRes.documents);
      setEpisodes(eps);
      setSharedAssets(shared);
      setEffectivePolicy(catalog.policy);

      const current = targetRef.current;
      if (current.kind === "episode") {
        try {
          const [detail, recs] = await Promise.all([
            api.loadEpisode(activeProject.handle, current.dirName),
            api.listEpisodeGenerations(activeProject.handle, current.dirName),
          ]);
          setEpisodeDetail(detail);
          setEpisodeRecords(recs);
        } catch {
          setEpisodeDetail(null);
          setEpisodeRecords([]);
        }
      } else if (current.kind === "tasks") {
        const recs = await api.listAllGenerations(activeProject.handle, 250);
        setAllRecords(recs);
      } else if (current.kind === "doc") {
        try {
          const snap = await api.read(activeProject.handle, current.path);
          const dirty =
            docEditingRef.current &&
            docSnapshotRef.current !== null &&
            docDraftRef.current !== docSnapshotRef.current.text;
          if (dirty && docSnapshotRef.current?.hash !== snap.hash) {
            setDocConflict(true);
          } else {
            setDocSnapshot(snap);
            setDocDraft(snap.text);
            setDocConflict(false);
          }
        } catch {
          setDocSnapshot(null);
        }
      }
      if (bumpMedia) {
        setRefreshKey((k) => k + 1);
      }
    },
    [],
  );

  // Load selected view whenever target changes
  useEffect(() => {
    if (!project) return;
    setDocEditing(false);
    setDocConflict(false);
    void refreshWorkspace(project, false).catch((e) => setError(errorMessage(e)));
  }, [project, target, refreshWorkspace]);

  // Automatic file-change detection via lightweight backend fingerprint + focus check
  useEffect(() => {
    if (!project) return;
    let alive = true;
    const check = async () => {
      try {
        const fp = await api.fingerprint(project.handle);
        if (!alive) return;
        if (fingerprintRef.current && fingerprintRef.current !== fp) {
          fingerprintRef.current = fp;
          await refreshWorkspace(project, true);
        } else if (!fingerprintRef.current) {
          fingerprintRef.current = fp;
        }
      } catch {
        // ignore transient polling error
      }
    };
    const timer = window.setInterval(() => void check(), 2200);
    const onFocus = () => void check();
    window.addEventListener("focus", onFocus);
    return () => {
      alive = false;
      window.clearInterval(timer);
      window.removeEventListener("focus", onFocus);
    };
  }, [project, refreshWorkspace]);

  const openPath = async (path: string, inspect = true) => {
    setBusy(true);
    setError("");
    try {
      if (inspect) {
        const list = await api.inspect(path);
        if (list.length > 0) {
          setCandidates({ root: path, list });
          return;
        }
      }
      if (project) {
        await api.close(project.handle).catch(() => {});
      }
      const opened = await api.open(path);
      fingerprintRef.current = "";
      setCandidates(null);
      setProject(opened);
      const eps = await api.listEpisodes(opened.handle);
      if (eps.length > 0) {
        setTarget({ kind: "episode", dirName: eps[0].dirName });
      } else {
        setTarget({ kind: "doc", path: "剧本大纲.md" });
      }
      if (opened.warning) setNotice(opened.warning);
      const prefs = await api.preferences();
      setRecent(prefs.recent);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const handleOpenDirectory = async () => {
    const chosen = await chooseDirectory();
    if (chosen) void openPath(chosen, true);
  };

  const openCreateModal = async () => {
    setError("");
    try {
      const prefs = await api.preferences();
      const dirs = prefs.newProjectDirectories;
      let voices = dirs?.voiceDirectory ?? "";
      if (!voices) {
        try {
          voices = defaultVoices || (await api.defaultVoiceDirectory());
          setDefaultVoices(voices);
        } catch {
          voices = "";
        }
      }
      setNewName("");
      setNewParent(dirs?.parent ?? "");
      setNewVoices(voices);
      setNewChars(dirs?.characterDirectory ?? "");
      setCreateOpen(true);
    } catch (e) {
      setError(errorMessage(e));
    }
  };

  const submitCreate = async (event: React.FormEvent) => {
    event.preventDefault();
    if (!newName.trim() || !newParent.trim()) return;
    setBusy(true);
    setError("");
    try {
      if (project) {
        await api.close(project.handle).catch(() => {});
      }
      const opened = await api.create(
        newParent.trim(),
        newName.trim(),
        newChars.trim() || undefined,
        newVoices.trim() || undefined,
      );
      fingerprintRef.current = "";
      setCreateOpen(false);
      setProject(opened);
      setTarget({ kind: "doc", path: "AGENTS.md" });
      setNotice("v2 项目已创建（未锁定视频模型，可直接用 Codex 打开）");
      const prefs = await api.preferences();
      setRecent(prefs.recent);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const submitNewEpisode = async (event: React.FormEvent) => {
    event.preventDefault();
    if (!project || !newEpTitle.trim()) return;
    const id = newEpId.trim() || String(episodes.length + 1).padStart(4, "0");
    setBusy(true);
    setError("");
    try {
      const detail = await api.initEpisode(project.handle, id, newEpTitle.trim());
      setNewEpisodeOpen(false);
      setNewEpId("");
      setNewEpTitle("");
      setTarget({ kind: "episode", dirName: detail.dirName });
      await refreshWorkspace(project, true);
      setNotice(`已初始化分集目录：episodes/${detail.dirName}`);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const goHome = async () => {
    if (project) {
      await api.close(project.handle).catch(() => {});
    }
    setProject(null);
    setEpisodeDetail(null);
    setDocSnapshot(null);
    fingerprintRef.current = "";
    await loadGlobalState().catch(() => {});
  };

  const saveCurrentDoc = async () => {
    if (!project || target.kind !== "doc" || !docSnapshot) return;
    try {
      const saved = await api.save(
        project.handle,
        target.path,
        docDraft,
        docSnapshot.hash,
      );
      setDocSnapshot(saved);
      setDocDraft(saved.text);
      setDocEditing(false);
      setDocConflict(false);
      setNotice("已保存");
    } catch (e) {
      setError(errorMessage(e));
    }
  };

  const filteredProjects = useMemo(
    () => filterAndSortProjects(recent, projectSearch),
    [recent, projectSearch],
  );
  const totalPages = projectPageCount(filteredProjects.length);
  const visibleProjects = projectPage(filteredProjects, currentPage);

  return (
    <div className="app-shell">
      <header className="topbar">
        <button
          className="brand"
          onClick={() => void goHome()}
          disabled={busy}
          aria-label={ui.home}
        >
          <span className="brand-mark">剧</span>
          <strong>
            DramaCraft<span>{ui.brand} v2</span>
          </strong>
        </button>

        <div className="breadcrumb">
          {project ? (
            <>
              <span>{ui.workbench}</span>
              <b>/</b>
              <strong>{project.metadata.name}</strong>
              <span className="pill">自动同步</span>
            </>
          ) : (
            <span>{ui.workbench}</span>
          )}
        </div>

        <span className="project-toolbar-spacer" />

        <div className="inline-actions">
          <button
            type="button"
            disabled={!desktop || busy}
            onClick={() => setApiDialog("video")}
          >
            视频 API 与策略 ({generationSettings.profiles.length})
          </button>
          <button
            type="button"
            disabled={!desktop || busy}
            onClick={() => setApiDialog("audio")}
          >
            音频 API
          </button>
        </div>
      </header>

      {!desktop && <div className="banner neutral">{ui.browser}</div>}
      {error && (
        <div role="alert" className="banner error">
          <span>{error}</span>
          <button onClick={() => setError("")} aria-label="关闭错误">
            ×
          </button>
        </div>
      )}
      {notice && (
        <div className="toast-host" aria-live="polite">
          <div role="status" className="toast toast-success">
            {notice}
          </div>
        </div>
      )}

      {!project ? (
        <main className="home-page">
          <div className="project-list-toolbar">
            <div className="project-list-heading">
              <h1 id="project-list-title">{ui.recent}</h1>
              <span className="muted">
                {ui.projectListResult(filteredProjects.length)} · 平台密钥跨项目共享，新建项目不锁定视频模型
              </span>
            </div>
            <div className="project-list-search">
              <input
                value={projectSearch}
                onChange={(e) => {
                  setProjectSearch(e.target.value);
                  setCurrentPage(1);
                }}
                placeholder={ui.searchProjects}
              />
            </div>
            <div className="project-list-actions">
              <button
                type="button"
                disabled={!desktop || busy}
                onClick={() => setApiDialog("video")}
              >
                平台设置
              </button>
              <button
                type="button"
                disabled={!desktop || busy}
                onClick={() => void handleOpenDirectory()}
              >
                {ui.open}
              </button>
              <button
                type="button"
                className="primary-button"
                disabled={!desktop || busy}
                onClick={() => void openCreateModal()}
              >
                + {ui.create}
              </button>
            </div>
          </div>

          <div className="project-list-panel">
            <div className="project-table-scroll">
              <table className="project-table" aria-labelledby="project-list-title">
                <thead>
                  <tr>
                    <th>{ui.projectName}</th>
                    <th>{ui.directoryPath}</th>
                    <th>{ui.projectActions}</th>
                  </tr>
                </thead>
                <tbody>
                  {visibleProjects.map((item) => (
                    <tr key={item.path}>
                      <td>
                        <button
                          className="recent-project-main"
                          disabled={busy}
                          onClick={() => void openPath(item.path, false)}
                        >
                          <strong>{item.name}</strong>
                        </button>
                      </td>
                      <td className="project-directory">{displayPath(item.path)}</td>
                      <td>
                        <div className="inline-actions">
                          <button
                            type="button"
                            onClick={() => void api.openInTerminal(item.path)}
                          >
                            终端
                          </button>
                          <button
                            type="button"
                            onClick={() => void api.openDirectory(item.path)}
                          >
                            目录
                          </button>
                          <button
                            type="button"
                            onClick={() =>
                              setRenameTarget({
                                item,
                                name: item.name,
                                renameFolder: false,
                              })
                            }
                          >
                            重命名
                          </button>
                          <button
                            type="button"
                            className="danger-button"
                            onClick={() => setRemoveTarget(item)}
                          >
                            移除
                          </button>
                        </div>
                      </td>
                    </tr>
                  ))}
                  {!visibleProjects.length && (
                    <tr>
                      <td colSpan={3}>
                        <div className="empty-panel">
                          <p className="muted">
                            {recent.length ? ui.noProjectMatch : ui.noRecent}
                          </p>
                        </div>
                      </td>
                    </tr>
                  )}
                </tbody>
              </table>
            </div>
            {totalPages > 1 && (
              <nav className="project-pagination">
                <button
                  disabled={currentPage === 1}
                  onClick={() => setCurrentPage((p) => Math.max(1, p - 1))}
                >
                  上一页
                </button>
                <span>
                  {currentPage} / {totalPages}
                </span>
                <button
                  disabled={currentPage === totalPages}
                  onClick={() => setCurrentPage((p) => Math.min(totalPages, p + 1))}
                >
                  下一页
                </button>
              </nav>
            )}
          </div>
        </main>
      ) : (
        <div className="workspace-v2">
          <div className="project-toolbar">
            <div className="project-location" title={displayPath(project.root)}>
              <span>{displayPath(project.root)}</span>
            </div>
            <div className="inline-actions">
              <button
                type="button"
                onClick={() =>
                  void navigator.clipboard
                    .writeText(displayPath(project.root))
                    .then(() => setNotice(ui.pathCopied))
                }
              >
                复制路径
              </button>
              <button
                type="button"
                onClick={() => void api.openInTerminal(project.root)}
              >
                在终端打开
              </button>
              <button
                type="button"
                onClick={() => void api.openDirectory(project.root)}
              >
                打开目录
              </button>
            </div>
            <span className="project-toolbar-spacer" />
            <button
              type="button"
              onClick={() =>
                void refreshWorkspace(project, true).then(() =>
                  setNotice("已刷新磁盘与任务状态"),
                )
              }
            >
              手动刷新
            </button>
          </div>

          <div className="workspace-body">
            <aside className="studio-sidebar">
              <section className="sidebar-section">
                <div className="sidebar-section-head">
                  <span>分集（{episodes.length}）</span>
                  <button
                    type="button"
                    className="text-button"
                    onClick={() => {
                      setNewEpId(String(episodes.length + 1).padStart(4, "0"));
                      setNewEpTitle("");
                      setNewEpisodeOpen(true);
                    }}
                  >
                    + 新建
                  </button>
                </div>
                <div className="sidebar-list">
                  {episodes.map((ep) => {
                    const active =
                      target.kind === "episode" && target.dirName === ep.dirName;
                    return (
                      <button
                        key={ep.dirName}
                        type="button"
                        className={`sidebar-item${active ? " is-active" : ""}`}
                        onClick={() =>
                          setTarget({ kind: "episode", dirName: ep.dirName })
                        }
                      >
                        <div className="sidebar-item-title">
                          <strong>{ep.episodeId}</strong> {ep.title}
                        </div>
                        <div className="sidebar-item-meta">
                          <span>
                            {ep.shotCount} 镜 · 成片 {ep.finalCount}
                          </span>
                          <span>
                            {ep.approvals.script.approved ? "G1✓" : "G1·"}{" "}
                            {ep.approvals.upscale.approved ? "G2✓" : "G2·"}
                          </span>
                        </div>
                      </button>
                    );
                  })}
                  {!episodes.length && (
                    <p className="sidebar-empty">暂无分集，可点「+ 新建」或让 Codex 执行 CLI 初始化。</p>
                  )}
                </div>
              </section>

              <section className="sidebar-section">
                <div className="sidebar-section-head">
                  <span>工作区</span>
                </div>
                <div className="sidebar-list">
                  <button
                    type="button"
                    className={`sidebar-item${target.kind === "shared" ? " is-active" : ""}`}
                    onClick={() => setTarget({ kind: "shared" })}
                  >
                    公共素材库 ({sharedAssets.length})
                  </button>
                  <button
                    type="button"
                    className={`sidebar-item${target.kind === "tasks" ? " is-active" : ""}`}
                    onClick={() => setTarget({ kind: "tasks" })}
                  >
                    生成任务账本 (SQLite)
                  </button>
                </div>
              </section>

              <section className="sidebar-section">
                <div className="sidebar-section-head">
                  <span>项目文档</span>
                </div>
                <div className="sidebar-list">
                  {documents.map((doc) => {
                    const active =
                      target.kind === "doc" && target.path === doc.path;
                    return (
                      <button
                        key={doc.path}
                        type="button"
                        className={`sidebar-item${active ? " is-active" : ""}`}
                        onClick={() => setTarget({ kind: "doc", path: doc.path })}
                      >
                        {doc.name}
                      </button>
                    );
                  })}
                </div>
              </section>
            </aside>

            <main className="studio-main">
              {target.kind === "episode" && episodeDetail && (
                <EpisodeWorkbench
                  project={project}
                  detail={episodeDetail}
                  records={episodeRecords}
                  sharedAssets={sharedAssets}
                  settings={generationSettings}
                  effectivePolicy={effectivePolicy}
                  refreshKey={refreshKey}
                  onReload={() => refreshWorkspace(project, true)}
                  onNotify={setNotice}
                  onError={setError}
                  onOpenSettings={() => setApiDialog("video")}
                  onOpenDoc={(path) => setTarget({ kind: "doc", path })}
                />
              )}
              {target.kind === "episode" && !episodeDetail && (
                <div className="empty-panel">
                  <p className="muted">正在加载分集…</p>
                </div>
              )}

              {target.kind === "shared" && (
                <SharedAssetsView
                  project={project}
                  assets={sharedAssets}
                  refreshKey={refreshKey}
                />
              )}

              {target.kind === "tasks" && (
                <TasksView
                  project={project}
                  records={allRecords}
                  onReload={() => refreshWorkspace(project, true)}
                  onPlay={(rec) => setGlobalPlayer(rec)}
                />
              )}

              {target.kind === "doc" && (
                <div className="studio-page doc-page">
                  <header className="studio-page-header">
                    <div>
                      <h2>{target.path}</h2>
                      <p className="muted">
                        Markdown / JSON 原件 · 支持 SHA-256 冲突保护保存
                      </p>
                    </div>
                    <div className="inline-actions">
                      {docEditing ? (
                        <>
                          <button
                            type="button"
                            onClick={() => {
                              setDocDraft(docSnapshot?.text ?? "");
                              setDocEditing(false);
                              setDocConflict(false);
                            }}
                          >
                            取消
                          </button>
                          <button
                            type="button"
                            className="primary-button"
                            disabled={!docSnapshot || docSnapshot.readonly}
                            onClick={() => void saveCurrentDoc()}
                          >
                            保存
                          </button>
                        </>
                      ) : (
                        <button
                          type="button"
                          disabled={!docSnapshot || docSnapshot.readonly}
                          onClick={() => setDocEditing(true)}
                        >
                          编辑
                        </button>
                      )}
                    </div>
                  </header>
                  {docConflict && (
                    <div className="banner conflict" role="alert">
                      <span>{ui.conflict}</span>
                      <button
                        type="button"
                        onClick={() => {
                          setDocEditing(false);
                          setDocConflict(false);
                          void refreshWorkspace(project, false);
                        }}
                      >
                        重新读取磁盘版本
                      </button>
                    </div>
                  )}
                  {docSnapshot ? (
                    docEditing || !target.path.endsWith(".md") ? (
                      <textarea
                        className="code-editor-area"
                        value={docDraft}
                        readOnly={!docEditing}
                        onChange={(e) => setDocDraft(e.target.value)}
                      />
                    ) : (
                      <div className="script-preview-box">
                        <Preview text={docSnapshot.text} />
                      </div>
                    )
                  ) : (
                    <div className="empty-panel">
                      <p className="muted">文件不存在或正在加载。</p>
                    </div>
                  )}
                </div>
              )}
            </main>
          </div>
        </div>
      )}

      {apiDialog === "video" && (
        <VideoApiDialog
          busy={busy}
          onClose={() => setApiDialog(null)}
          onSaved={(saved) => {
            const migrated = migrateGenerationSettings(saved);
            setGenerationSettings(migrated);
            setEffectivePolicy(migrated.policy ?? DEFAULT_GENERATION_POLICY);
            setNotice("视频 API 与生成策略已保存");
            if (project) void refreshWorkspace(project, false);
          }}
        />
      )}

      {apiDialog === "audio" && (
        <AudioApiDialog
          busy={busy}
          onClose={() => setApiDialog(null)}
          onSaved={() => setNotice("音频 API 设置已保存")}
        />
      )}

      {createOpen && (
        <div className="modal-backdrop" onClick={() => !busy && setCreateOpen(false)}>
          <section
            className="modal"
            role="dialog"
            aria-modal="true"
            onClick={(e) => e.stopPropagation()}
          >
            <h2>创建新短剧项目（v2）</h2>
            <p className="muted">
              不再锁定视频模型；创建后自动生成 <code>AGENTS.md</code>、<code>原始剧本/</code>、<code>公共素材/</code> 与 <code>episodes/</code>。
            </p>
            <form onSubmit={(e) => void submitCreate(e)}>
              <label>
                项目名称
                <input
                  autoFocus
                  required
                  value={newName}
                  placeholder="例如：殿前纪事"
                  onChange={(e) => setNewName(e.target.value)}
                />
              </label>
              <label>
                父目录
                <div className="directory-input">
                  <input
                    required
                    value={newParent}
                    placeholder="选择项目存放父目录"
                    onChange={(e) => setNewParent(e.target.value)}
                  />
                  <button
                    type="button"
                    onClick={() =>
                      void chooseDirectory().then((d) => d && setNewParent(d))
                    }
                  >
                    选择
                  </button>
                </div>
              </label>
              <label>
                声音目录（可选，供 AGENTS.md 参考）
                <div className="directory-input">
                  <input
                    value={newVoices}
                    placeholder="留空则使用项目内配音目录"
                    onChange={(e) => setNewVoices(e.target.value)}
                  />
                  <button
                    type="button"
                    onClick={() =>
                      void chooseDirectory().then((d) => d && setNewVoices(d))
                    }
                  >
                    选择
                  </button>
                </div>
              </label>
              <label>
                角色目录（可选）
                <div className="directory-input">
                  <input
                    value={newChars}
                    placeholder="留空则在公共素材/角色/中生成"
                    onChange={(e) => setNewChars(e.target.value)}
                  />
                  <button
                    type="button"
                    onClick={() =>
                      void chooseDirectory().then((d) => d && setNewChars(d))
                    }
                  >
                    选择
                  </button>
                </div>
              </label>
              <div className="modal-actions">
                <button type="button" onClick={() => setCreateOpen(false)}>
                  取消
                </button>
                <button type="submit" className="primary-button" disabled={busy}>
                  {busy ? "创建中…" : "创建项目"}
                </button>
              </div>
            </form>
          </section>
        </div>
      )}

      {newEpisodeOpen && (
        <div
          className="modal-backdrop"
          onClick={() => !busy && setNewEpisodeOpen(false)}
        >
          <section
            className="modal"
            role="dialog"
            aria-modal="true"
            onClick={(e) => e.stopPropagation()}
          >
            <h2>新建分集目录</h2>
            <p className="muted">
              将在 <code>episodes/</code> 下创建独立目录及 <code>配音 / 素材 / 验收 / 音轨 / 制作 / 字幕</code> 子目录。
            </p>
            <form onSubmit={(e) => void submitNewEpisode(e)}>
              <label>
                集号
                <input
                  value={newEpId}
                  placeholder="如 0001"
                  onChange={(e) => setNewEpId(e.target.value)}
                />
              </label>
              <label>
                分集标题
                <input
                  autoFocus
                  required
                  value={newEpTitle}
                  placeholder="例如：殿前归信"
                  onChange={(e) => setNewEpTitle(e.target.value)}
                />
              </label>
              <div className="modal-actions">
                <button type="button" onClick={() => setNewEpisodeOpen(false)}>
                  取消
                </button>
                <button type="submit" className="primary-button" disabled={busy}>
                  {busy ? "创建中…" : "创建分集"}
                </button>
              </div>
            </form>
          </section>
        </div>
      )}

      {candidates && (
        <div className="modal-backdrop" onClick={() => setCandidates(null)}>
          <section
            className="modal"
            role="dialog"
            aria-modal="true"
            onClick={(e) => e.stopPropagation()}
          >
            <h2>选择要打开的项目</h2>
            <div className="candidate-list">
              {candidates.list.map((c) => (
                <button
                  key={c.path}
                  type="button"
                  onClick={() => void openPath(c.path, false)}
                >
                  {c.name}
                </button>
              ))}
            </div>
            <div className="modal-actions">
              <button type="button" onClick={() => setCandidates(null)}>
                取消
              </button>
            </div>
          </section>
        </div>
      )}

      {renameTarget && (
        <div className="modal-backdrop" onClick={() => setRenameTarget(null)}>
          <section
            className="modal"
            role="dialog"
            aria-modal="true"
            onClick={(e) => e.stopPropagation()}
          >
            <h2>重命名项目</h2>
            <form
              onSubmit={(e) => {
                e.preventDefault();
                void api
                  .renameRecent(
                    renameTarget.item.path,
                    renameTarget.name.trim(),
                    renameTarget.renameFolder,
                  )
                  .then((prefs) => {
                    setRecent(prefs.recent);
                    setRenameTarget(null);
                  })
                  .catch((err) => setError(errorMessage(err)));
              }}
            >
              <label>
                新名称
                <input
                  autoFocus
                  required
                  value={renameTarget.name}
                  onChange={(e) =>
                    setRenameTarget({ ...renameTarget, name: e.target.value })
                  }
                />
              </label>
              <label className="checkbox-label">
                <input
                  type="checkbox"
                  checked={renameTarget.renameFolder}
                  onChange={(e) =>
                    setRenameTarget({
                      ...renameTarget,
                      renameFolder: e.target.checked,
                    })
                  }
                />
                同步修改文件夹名称
              </label>
              <div className="modal-actions">
                <button type="button" onClick={() => setRenameTarget(null)}>
                  取消
                </button>
                <button type="submit" className="primary-button">
                  保存
                </button>
              </div>
            </form>
          </section>
        </div>
      )}

      {removeTarget && (
        <div className="modal-backdrop" onClick={() => setRemoveTarget(null)}>
          <section
            className="modal confirmation-modal"
            role="alertdialog"
            aria-modal="true"
            onClick={(e) => e.stopPropagation()}
          >
            <h2>从列表移除</h2>
            <p>
              确定从最近项目列表移除「{removeTarget.name}」？不会删除磁盘目录。
            </p>
            <div className="modal-actions">
              <button type="button" onClick={() => setRemoveTarget(null)}>
                取消
              </button>
              <button
                type="button"
                className="danger-button"
                onClick={() =>
                  void api
                    .removeRecent(removeTarget.path)
                    .then((prefs) => {
                      setRecent(prefs.recent);
                      setRemoveTarget(null);
                    })
                    .catch((err) => setError(errorMessage(err)))
                }
              >
                确认移除
              </button>
            </div>
          </section>
        </div>
      )}

      {globalPlayer && project && globalPlayer.localFile && (
        <VideoPlayerModal
          project={project}
          document={globalPlayer.document}
          reference={globalPlayer.localFile}
          title={`${globalPlayer.shotId} · ${globalPlayer.resolution}`}
          refreshKey={refreshKey}
          generation={{
            prompt: globalPlayer.prompt,
            duration: globalPlayer.duration,
            resolution: globalPlayer.resolution,
            seed: globalPlayer.seed,
            taskId: globalPlayer.taskId,
            createdAt: globalPlayer.createdAt,
          }}
          onClose={() => setGlobalPlayer(null)}
        />
      )}
    </div>
  );
}

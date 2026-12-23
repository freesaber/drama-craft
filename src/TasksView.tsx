import { useMemo, useState } from "react";
import { api, errorMessage } from "./api";
import { ui } from "./i18n";
import type { Project, RenderJobRecord, TtsJobRecord } from "./types";

function formatElapsed(ms?: number | null) {
  if (ms === null || ms === undefined) return "—";
  if (ms < 1000) return `${ms}ms`;
  return `${(ms / 1000).toFixed(1)}s`;
}

function episodeLabel(doc: string) {
  const parts = doc.split("/");
  return parts[0] === "episodes" && parts[1] ? parts[1] : doc;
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

export default function TasksView({
  project,
  renderJobs,
  ttsJobs,
  onReload,
  onPlayRender,
}: {
  project: Project;
  renderJobs: RenderJobRecord[];
  ttsJobs: TtsJobRecord[];
  onReload: () => Promise<void>;
  onPlayRender: (job: RenderJobRecord) => void;
}) {
  const [tab, setTab] = useState<"render" | "tts">("render");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  const activeRenderCount = useMemo(
    () => renderJobs.filter((r) => !isTerminal(r.status)).length,
    [renderJobs],
  );

  const pollRender = async (taskId: string) => {
    setBusy(true);
    setError("");
    try {
      await api.pollRender(project.handle, taskId);
      await onReload();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const deleteRender = async (job: RenderJobRecord) => {
    setBusy(true);
    setError("");
    try {
      await api.deleteRenderJob(project.handle, job.document, job.shotId, job.taskId);
      await onReload();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const deleteTts = async (job: TtsJobRecord) => {
    setBusy(true);
    setError("");
    try {
      await api.deleteTtsJob(project.handle, job.taskId);
      await onReload();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="studio-page">
      <header className="studio-page-header">
        <div>
          <h2>任务账本（SQLite）</h2>
          <p className="muted">
            记录所有本地 Blender 装配/预览、导出渲染包、云端 Worker 渲染与逐句 TTS 配音任务（进行中 {activeRenderCount}）。
          </p>
        </div>
        <div className="mode-switch">
          <button
            type="button"
            aria-pressed={tab === "render"}
            onClick={() => setTab("render")}
          >
            渲染任务 ({renderJobs.length})
          </button>
          <button
            type="button"
            aria-pressed={tab === "tts"}
            onClick={() => setTab("tts")}
          >
            TTS 配音 ({ttsJobs.length})
          </button>
        </div>
      </header>

      {error && (
        <p className="warning-text" role="alert">
          {error}
        </p>
      )}

      {tab === "render" ? (
        !renderJobs.length ? (
          <div className="empty-panel">
            <p className="muted">暂无渲染任务记录。</p>
          </div>
        ) : (
          <div className="project-list-panel">
            <div className="project-table-scroll">
              <table className="project-table tasks-table">
                <thead>
                  <tr>
                    <th>分集 / 镜号</th>
                    <th>方式 / 引擎</th>
                    <th>规格 / 帧范围</th>
                    <th>状态 / 进度</th>
                    <th>耗时</th>
                    <th>产物 / 错误</th>
                    <th>操作</th>
                  </tr>
                </thead>
                <tbody>
                  {renderJobs.map((job) => {
                    const terminal = isTerminal(job.status);
                    const isVideo = Boolean(job.localFile?.toLowerCase().endsWith(".mp4"));
                    return (
                      <tr key={job.taskId}>
                        <td>
                          <strong>{episodeLabel(job.document)}</strong>
                          <div className="muted">{job.shotId}</div>
                        </td>
                        <td>
                          <div>{ui.labels.backend(job.backend)}</div>
                          <small className="muted">{ui.labels.engine(job.engine)}</small>
                        </td>
                        <td>
                          <div>{job.resolution} · {job.samples} smp</div>
                          <small className="muted">
                            {job.frameStart}–{job.frameEnd}f @ {job.fps}fps
                          </small>
                        </td>
                        <td>
                          <span className={`pill status-${job.status.toLowerCase()}`}>
                            {ui.labels.jobStatus(job.status)}
                          </span>
                          {job.progressTotal > 0 && (
                            <div className="muted">
                              {job.progressFrame}/{job.progressTotal}f
                            </div>
                          )}
                        </td>
                        <td>{formatElapsed(job.elapsedMs)}</td>
                        <td className="task-detail-cell">
                          {job.localFile && <code>{job.localFile}</code>}
                          {job.error && <div className="warning-text">{job.error}</div>}
                        </td>
                        <td>
                          <div className="inline-actions">
                            {isVideo && (
                              <button type="button" onClick={() => onPlayRender(job)}>
                                播放
                              </button>
                            )}
                            {job.backend === "http_worker" &&
                              (!terminal || job.status === "download_failed") && (
                                <button
                                  type="button"
                                  disabled={busy}
                                  onClick={() => void pollRender(job.taskId)}
                                >
                                  刷新
                                </button>
                              )}
                            {terminal && (
                              <button
                                type="button"
                                className="danger-button"
                                disabled={busy}
                                onClick={() => void deleteRender(job)}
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
            </div>
          </div>
        )
      ) : !ttsJobs.length ? (
        <div className="empty-panel">
          <p className="muted">暂无 TTS 配音任务记录。</p>
        </div>
      ) : (
        <div className="project-list-panel">
          <div className="project-table-scroll">
            <table className="project-table tasks-table">
              <thead>
                <tr>
                  <th>分集 / 镜号 / 句号</th>
                  <th>角色 / 台词</th>
                  <th>平台 / 模型</th>
                  <th>真实时长</th>
                  <th>状态</th>
                  <th>音频 / 错误</th>
                  <th>操作</th>
                </tr>
              </thead>
              <tbody>
                {ttsJobs.map((job) => (
                  <tr key={job.taskId}>
                    <td>
                      <strong>{episodeLabel(job.document)}</strong>
                      <div className="muted">
                        {job.shotId} · {job.lineId}
                      </div>
                    </td>
                    <td>
                      <div>{job.speaker || job.characterId}</div>
                      <small className="muted">{job.text}</small>
                    </td>
                    <td>
                      <div>{ui.labels.platform(job.platform)}</div>
                      <small className="muted">{job.model || "—"}</small>
                    </td>
                    <td>
                      {job.durationSec ? `${job.durationSec.toFixed(2)}s` : "—"}
                    </td>
                    <td>
                      <span className={`pill status-${job.status.toLowerCase()}`}>
                        {ui.labels.jobStatus(job.status)}
                      </span>
                    </td>
                    <td className="task-detail-cell">
                      {job.localFile && <code>{job.localFile}</code>}
                      {job.error && <div className="warning-text">{job.error}</div>}
                    </td>
                    <td>
                      {isTerminal(job.status) && (
                        <button
                          type="button"
                          className="danger-button"
                          disabled={busy}
                          onClick={() => void deleteTts(job)}
                        >
                          删除
                        </button>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}
    </div>
  );
}

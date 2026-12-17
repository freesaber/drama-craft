import { useMemo, useState } from "react";
import { api, errorMessage } from "./api";
import { ui } from "./i18n";
import type { GenerationRecord, Project } from "./types";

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

function episodeLabelFromDoc(doc: string) {
  const parts = doc.split("/");
  return parts[0] === "episodes" && parts[1] ? parts[1] : doc;
}

export default function TasksView({
  project,
  records,
  onReload,
  onPlay,
}: {
  project: Project;
  records: GenerationRecord[];
  onReload: () => Promise<void>;
  onPlay: (record: GenerationRecord) => void;
}) {
  const [filterStatus, setFilterStatus] = useState("all");
  const [filterTier, setFilterTier] = useState("all");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  const activeCount = useMemo(
    () => records.filter((r) => !isTerminal(r.status)).length,
    [records],
  );

  const visible = useMemo(
    () =>
      records.filter((r) => {
        if (filterStatus === "active" && isTerminal(r.status)) return false;
        if (filterStatus === "completed" && !["completed", "success", "succeeded"].includes(r.status.toLowerCase())) return false;
        if (filterStatus === "failed" && !["failed", "error", "download_failed"].includes(r.status.toLowerCase())) return false;
        if (filterTier !== "all" && (r.tier ?? "manual") !== filterTier) return false;
        return true;
      }),
    [records, filterStatus, filterTier],
  );

  const pollAll = async () => {
    setBusy(true);
    setError("");
    try {
      await api.pollAllActive(project.handle);
      await onReload();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const pollOne = async (taskId: string) => {
    setBusy(true);
    setError("");
    try {
      await api.pollGeneration(project.handle, taskId);
      await onReload();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const removeOne = async (record: GenerationRecord) => {
    setBusy(true);
    setError("");
    try {
      await api.deleteGeneration(
        project.handle,
        record.document,
        record.shotId,
        record.taskId,
      );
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
          <h2>任务记录</h2>
          <p className="muted">
            查看本项目中所有自动与手动提交的生成记录，当前进行中 {activeCount} 条。
          </p>
        </div>
        <div className="inline-actions">
          <select
            value={filterStatus}
            onChange={(e) => setFilterStatus(e.target.value)}
          >
            <option value="all">全部状态 ({records.length})</option>
            <option value="active">进行中 ({activeCount})</option>
            <option value="completed">已完成</option>
            <option value="failed">失败</option>
          </select>
          <select
            value={filterTier}
            onChange={(e) => setFilterTier(e.target.value)}
          >
            <option value="all">全部画质</option>
            <option value="draft">低清</option>
            <option value="final">高清</option>
            <option value="manual">手动</option>
          </select>
          <button
            type="button"
            className="primary-button"
            disabled={busy || activeCount === 0}
            onClick={() => void pollAll()}
          >
            {busy ? "刷新中…" : `刷新进行中 (${activeCount})`}
          </button>
        </div>
      </header>

      {error && (
        <p className="warning-text" role="alert">
          {error}
        </p>
      )}

      {!visible.length ? (
        <div className="empty-panel">
          <p className="muted">暂无匹配的生成记录。</p>
        </div>
      ) : (
        <div className="project-list-panel">
          <div className="project-table-scroll">
            <table className="project-table tasks-table">
              <thead>
                <tr>
                  <th>分集 / 镜号</th>
                  <th>平台 / 模型</th>
                  <th>画质 / 分辨率</th>
                  <th>状态</th>
                  <th>本地文件 / 错误</th>
                  <th>时间</th>
                  <th>操作</th>
                </tr>
              </thead>
              <tbody>
                {visible.map((record) => {
                  const terminal = isTerminal(record.status);
                  return (
                    <tr key={record.taskId}>
                      <td>
                        <strong>{episodeLabelFromDoc(record.document)}</strong>
                        <div className="muted">{record.shotId} · {ui.generation.durationLabel(record.duration)}</div>
                      </td>
                      <td>
                        <div>{ui.labels.platform(record.platform)}</div>
                        <small className="muted">{record.model || record.provider?.profileId || "—"}</small>
                      </td>
                      <td>
                        <span className={`pill tier-${record.tier ?? "manual"}`}>
                          {ui.labels.tier(record.tier)}
                        </span>
                        <div className="muted">{record.resolution}</div>
                      </td>
                      <td>
                        <span className={`pill status-${record.status.toLowerCase()}`}>
                          {ui.generation.status(record.status)}
                        </span>
                      </td>
                      <td className="task-detail-cell">
                        {record.localFile && <code>{record.localFile}</code>}
                        {record.error && (
                          <div className="warning-text" title={record.error}>
                            {record.error}
                          </div>
                        )}
                      </td>
                      <td>
                        <small className="muted">
                          {new Date(record.createdAt).toLocaleString("zh-CN")}
                        </small>
                      </td>
                      <td>
                        <div className="inline-actions">
                          {record.localFile && (
                            <button type="button" onClick={() => onPlay(record)}>
                              播放
                            </button>
                          )}
                          {(!terminal || record.status === "download_failed") && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => void pollOne(record.taskId)}
                            >
                              {record.status === "download_failed" ? "重试下载" : "刷新"}
                            </button>
                          )}
                          {terminal && (
                            <button
                              type="button"
                              className="danger-button"
                              disabled={busy}
                              onClick={() => void removeOne(record)}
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
      )}
    </div>
  );
}

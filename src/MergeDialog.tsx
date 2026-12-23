import { useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { api, errorMessage } from "./api";
import { ui } from "./i18n";
import { withMediaRevision } from "./mediaUrl";
import type { EpisodeManifest, MergeEpisodeResult, Project } from "./types";

type Row = {
  shotId: string;
  shotTitle: string;
  localFile: string;
  duration: number;
  exists: boolean;
  discarded: boolean;
};

function MergePreview({
  project,
  document,
  row,
  refreshKey,
}: {
  project: Project;
  document: string;
  row: Row | undefined;
  refreshKey: number;
}) {
  const [src, setSrc] = useState("");
  const [error, setError] = useState("");
  const [failed, setFailed] = useState(false);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    let alive = true;
    setSrc("");
    setError("");
    setFailed(false);
    if (!row?.exists || !row.localFile) {
      setLoading(false);
      return;
    }
    setLoading(true);
    void api
      .media(project.handle, document, row.localFile)
      .then((media) => {
        if (!alive) return;
        if (!media.exists || !media.path || media.kind !== "video") return;
        setSrc(withMediaRevision(convertFileSrc(media.path), media.revision));
      })
      .catch((e) => {
        if (alive) setError(errorMessage(e));
      })
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [project.handle, document, row?.shotId, row?.localFile, row?.exists, refreshKey]);

  if (!row) {
    return <div className="merge-preview-empty">{ui.batch.mergePreviewEmpty}</div>;
  }

  return (
    <div className="merge-preview-stage">
      <div className="merge-preview-meta">
        <strong>
          {row.shotId}
          {row.shotTitle ? ` · ${row.shotTitle}` : ""}
        </strong>
        <span title={row.localFile || undefined}>
          {row.exists ? row.localFile : ui.batch.missingVideo}
        </span>
      </div>
      {error && (
        <p className="generation-error" role="alert">
          {error}
        </p>
      )}
      {src && !failed ? (
        <video
          key={src}
          className="merge-preview-player"
          src={src}
          controls
          playsInline
          autoPlay
          onError={() => setFailed(true)}
        />
      ) : (
        <div className="merge-preview-empty">
          {loading
            ? ui.batch.checking
            : failed
              ? "视频解码失败，无法预览"
              : ui.batch.mergePreviewEmpty}
        </div>
      )}
    </div>
  );
}

export default function MergeDialog({
  project,
  episodeDir,
  documentPath,
  manifest,
  refreshKey,
  onClose,
  onMerged,
}: {
  project: Project;
  episodeDir: string;
  documentPath: string;
  manifest: EpisodeManifest;
  refreshKey: number;
  onClose: () => void;
  onMerged: (result: MergeEpisodeResult) => void;
}) {
  const [checking, setChecking] = useState(true);
  const [rows, setRows] = useState<Row[]>([]);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [activeId, setActiveId] = useState("");
  const [error, setError] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const submittingRef = useRef(false);

  const preferred = rows.filter((row) => row.exists && !row.discarded);
  const allSelected =
    preferred.length > 0 && preferred.every((row) => selected.has(row.shotId));
  const someSelected = rows.some((row) => row.exists && selected.has(row.shotId));
  const selectAllRef = useRef<HTMLInputElement>(null);
  const active =
    rows.find((row) => row.shotId === activeId) ??
    rows.find((row) => row.exists) ??
    rows[0];

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !submittingRef.current) {
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose]);

  useEffect(() => {
    let alive = true;
    setChecking(true);
    setError("");
    void (async () => {
      try {
        const next: Row[] = await Promise.all(
          manifest.shots.map(async (shot) => {
            const localFile = (shot.selectedVideo ?? "").trim();
            let exists = false;
            if (localFile) {
              try {
                const media = await api.media(
                  project.handle,
                  documentPath,
                  localFile,
                );
                exists = Boolean(media.exists && media.kind === "video");
              } catch {
                exists = false;
              }
            }
            return {
              shotId: shot.id,
              shotTitle: shot.title,
              localFile,
              duration: shot.duration > 0 ? shot.duration : 0,
              exists,
              discarded: shot.status === "discarded",
            };
          }),
        );
        if (!alive) return;
        setRows(next);
        const defaults = next
          .filter((row) => row.exists && !row.discarded)
          .map((row) => row.shotId);
        setSelected(new Set(defaults));
        setActiveId(
          next.find((row) => row.exists && !row.discarded)?.shotId ??
            next.find((row) => row.exists)?.shotId ??
            next[0]?.shotId ??
            "",
        );
      } catch (e) {
        if (alive) setError(errorMessage(e));
      } finally {
        if (alive) setChecking(false);
      }
    })();
    return () => {
      alive = false;
    };
  }, [documentPath, manifest.shots, project.handle, refreshKey]);

  useEffect(() => {
    if (selectAllRef.current) {
      selectAllRef.current.indeterminate = someSelected && !allSelected;
    }
  }, [allSelected, someSelected]);

  const toggle = (shotId: string) =>
    setSelected((current) => {
      const next = new Set(current);
      if (next.has(shotId)) next.delete(shotId);
      else next.add(shotId);
      return next;
    });

  const toggleAll = () =>
    setSelected(
      allSelected ? new Set() : new Set(preferred.map((row) => row.shotId)),
    );

  const selectedItems = rows.filter(
    (row) => row.exists && selected.has(row.shotId),
  );
  const totalDuration = selectedItems.reduce((sum, row) => sum + row.duration, 0);

  const submit = async () => {
    if (submittingRef.current || !selectedItems.length) return;
    submittingRef.current = true;
    setSubmitting(true);
    setError("");
    try {
      const res = await api.mergeEpisode(
        project.handle,
        episodeDir,
        selectedItems.map((item) => item.localFile),
        "",
      );
      onMerged(res);
    } catch (e) {
      submittingRef.current = false;
      setSubmitting(false);
      setError(errorMessage(e));
    }
  };

  return (
    <div
      className="modal-backdrop"
      onClick={(event) => {
        if (event.target === event.currentTarget && !submitting) {
          onClose();
        }
      }}
    >
      <div
        className="modal batch-modal merge-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="batch-merge-title"
        onClick={(event) => event.stopPropagation()}
      >
        <header className="modal-head">
          <div>
            <h2 id="batch-merge-title">
              {ui.batch.mergeTitle} · 第 {manifest.episodeId} 集 {manifest.title}
            </h2>
            <p className="muted">
              勾选需要拼接的分镜视频，按分镜顺序合并并自动按时间戳命名（如 成片_YYYYMMDD-HHMMSS.mp4）。点击左侧行可在右侧预览。
            </p>
          </div>
          <button
            type="button"
            disabled={submitting}
            onClick={onClose}
          >
            关闭
          </button>
        </header>

        {checking ? (
          <p className="muted">{ui.batch.checking}</p>
        ) : rows.length ? (
          <div className="merge-layout">
            <div className="batch-shot-table-wrap merge-list">
              <table className="batch-shot-table is-selectable">
                <thead>
                  <tr>
                    <th className="batch-shot-check">
                      <input
                        ref={selectAllRef}
                        type="checkbox"
                        checked={allSelected}
                        disabled={submitting || !preferred.length}
                        aria-label={ui.batch.selectAll}
                        onChange={toggleAll}
                      />
                    </th>
                    <th className="batch-shot-id">{ui.batch.shotId}</th>
                    <th>{ui.batch.shotTitle}</th>
                    <th>{ui.batch.currentVideo}</th>
                    <th className="batch-shot-duration">{ui.batch.duration}</th>
                  </tr>
                </thead>
                <tbody>
                  {rows.map((row) => {
                    const checked = selected.has(row.shotId);
                    const current = row.shotId === active?.shotId;
                    return (
                      <tr
                        key={row.shotId}
                        className={[
                          !row.exists ? "is-disabled" : "",
                          row.discarded ? "is-discarded" : "",
                          current ? "is-active" : "",
                        ]
                          .filter(Boolean)
                          .join(" ")}
                        onClick={() => setActiveId(row.shotId)}
                      >
                        <td className="batch-shot-check">
                          <input
                            type="checkbox"
                            checked={checked}
                            disabled={submitting || !row.exists}
                            aria-label={row.shotId}
                            onClick={(event) => {
                              event.stopPropagation();
                              setActiveId(row.shotId);
                            }}
                            onChange={() => {
                              if (row.exists) toggle(row.shotId);
                            }}
                          />
                        </td>
                        <td className="batch-shot-id">
                          <code>{row.shotId}</code>
                        </td>
                        <td
                          className="batch-shot-title"
                          title={row.shotTitle || undefined}
                        >
                          {row.shotTitle || "—"}
                          {row.discarded ? (
                            <span className="merge-discarded-tag">已弃用</span>
                          ) : null}
                        </td>
                        <td
                          className="batch-shot-title"
                          title={row.localFile || undefined}
                        >
                          {row.exists
                            ? row.localFile
                            : row.localFile
                              ? `${row.localFile}（${ui.batch.missingVideo}）`
                              : ui.batch.missingVideo}
                        </td>
                        <td className="batch-shot-duration">
                          {row.duration > 0 ? `${row.duration}s` : "—"}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
            <aside className="merge-preview" aria-label={ui.batch.mergePreview}>
              <MergePreview
                project={project}
                document={documentPath}
                row={active}
                refreshKey={refreshKey}
              />
            </aside>
          </div>
        ) : (
          <p className="muted">{ui.batch.mergeEmpty}</p>
        )}

        {error && (
          <p className="generation-error" role="alert">
            {error}
          </p>
        )}

        <div className="modal-actions">
          <span className="muted">
            {ui.batch.selected(selectedItems.length)}
            {totalDuration > 0 ? `（约 ${totalDuration}s）` : ""}
          </span>
          <button type="button" disabled={submitting} onClick={onClose}>
            取消
          </button>
          <button
            type="button"
            className="primary-button"
            disabled={submitting || !selectedItems.length}
            onClick={() => void submit()}
          >
            {submitting ? ui.batch.merging : ui.batch.mergeConfirm}
          </button>
        </div>
      </div>
    </div>
  );
}

import { useMemo, useState } from "react";
import { api, errorMessage } from "./api";
import type {
  BlenderConfig,
  CatalogRoute,
  Project,
  RenderBackend,
  RenderEngine,
  ShotManifest,
  SubmitRenderResult,
} from "./types";

export default function RenderShotModal({
  project,
  episodeDir,
  shot,
  blenderConfig,
  renderRoutes,
  onClose,
  onDone,
}: {
  project: Project;
  episodeDir: string;
  shot: ShotManifest;
  blenderConfig: BlenderConfig;
  renderRoutes: CatalogRoute[];
  onClose: () => void;
  onDone: (res: SubmitRenderResult) => void;
}) {
  const readyRoutes = useMemo(
    () => renderRoutes.filter((r) => r.executable),
    [renderRoutes],
  );
  const [backend, setBackend] = useState<RenderBackend>(
    readyRoutes.length > 0 ? "http_worker" : "bundle_export",
  );
  const [engine, setEngine] = useState<RenderEngine>(
    backend === "local_workbench"
      ? "workbench"
      : backend === "local_eevee"
        ? "eevee"
        : "cycles",
  );
  const [tier, setTier] = useState<"preview" | "final" | "assemble" | "bundle">(
    "final",
  );
  const [width, setWidth] = useState(blenderConfig.finalWidth);
  const [height, setHeight] = useState(blenderConfig.finalHeight);
  const [samples, setSamples] = useState(blenderConfig.finalSamples);
  const [outputMode, setOutputMode] = useState<"mp4" | "png_sequence">(
    blenderConfig.finalOutputMode,
  );
  const [routeId, setRouteId] = useState(readyRoutes[0]?.id ?? "");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState("");

  const applyBackendPreset = (next: RenderBackend) => {
    setBackend(next);
    if (next === "assemble") {
      setTier("assemble");
      setEngine("workbench");
    } else if (next === "local_workbench") {
      setTier("preview");
      setEngine("workbench");
      setWidth(blenderConfig.previewWidth);
      setHeight(blenderConfig.previewHeight);
      setSamples(8);
      setOutputMode("mp4");
    } else if (next === "local_eevee") {
      setTier("preview");
      setEngine("eevee");
      setWidth(blenderConfig.previewWidth);
      setHeight(blenderConfig.previewHeight);
      setSamples(blenderConfig.previewSamples);
      setOutputMode("mp4");
    } else if (next === "bundle_export") {
      setTier("bundle");
      setEngine("cycles");
      setWidth(blenderConfig.finalWidth);
      setHeight(blenderConfig.finalHeight);
      setSamples(blenderConfig.finalSamples);
      setOutputMode(blenderConfig.finalOutputMode);
    } else {
      setTier("final");
      setEngine("cycles");
      setWidth(blenderConfig.finalWidth);
      setHeight(blenderConfig.finalHeight);
      setSamples(blenderConfig.finalSamples);
      setOutputMode(blenderConfig.finalOutputMode);
    }
  };

  const handleSubmit = async () => {
    setSubmitting(true);
    setError("");
    try {
      const res = await api.submitRender(project.handle, {
        episode: episodeDir,
        shotId: shot.id,
        backend,
        tier,
        engine,
        width,
        height,
        samples,
        outputMode,
        route: backend === "http_worker" ? routeId || undefined : undefined,
      });
      onDone(res);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="modal-backdrop" onMouseDown={() => !submitting && onClose()}>
      <section
        className="modal"
        style={{ width: "min(560px, 92vw)" }}
        role="dialog"
        aria-modal="true"
        onMouseDown={(e) => e.stopPropagation()}
      >
        <button type="button" className="modal-close" onClick={onClose} aria-label="关闭">
          ×
        </button>
        <h2>
          装配 / 渲染 · {shot.id} {shot.title}
        </h2>
        <p className="muted">
          当前帧范围：{shot.timing.frameStart}–{shot.timing.frameEnd}（{shot.timing.durationSec.toFixed(2)}s @ {shot.timing.fps}fps）
        </p>

        {error && (
          <p className="warning-text" role="alert">
            {error}
          </p>
        )}

        <div style={{ display: "grid", gap: 10 }}>
          <label>
            执行方式
            <select
              value={backend}
              onChange={(e) => applyBackendPreset(e.target.value as RenderBackend)}
            >
              <option value="bundle_export">导出云端渲染包 .zip（推荐：任意手动开机 GPU 实例）</option>
              <option value="http_worker">提交远端 HTTP Worker（已部署 blender_render_worker.py）</option>
              <option value="assemble">仅本地 Blender 3.6 装配打包（保存自包含 .blend）</option>
              <option value="local_workbench">本地白模预览（Workbench，低开销适合老核显）</option>
              <option value="local_eevee">本地 EEVEE 渲染（老核显可能较慢）</option>
            </select>
          </label>

          {backend === "http_worker" && (
            <label>
              渲染路由
              <select value={routeId} onChange={(e) => setRouteId(e.target.value)}>
                {readyRoutes.length === 0 ? (
                  <option value="">暂无可用远端渲染路由，请先在设置中添加</option>
                ) : (
                  readyRoutes.map((r) => (
                    <option key={r.id} value={r.id}>
                      {r.name} ({r.platformLabel})
                    </option>
                  ))
                )}
              </select>
            </label>
          )}

          {backend !== "assemble" && (
            <>
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
                <label>
                  渲染引擎
                  <select
                    value={engine}
                    onChange={(e) => setEngine(e.target.value as RenderEngine)}
                  >
                    <option value="cycles">Cycles（云端 GPU 推荐）</option>
                    <option value="eevee">EEVEE（Linux 需 xvfb-run）</option>
                    <option value="workbench">Workbench 白模</option>
                  </select>
                </label>
                <label>
                  采样数
                  <input
                    type="number"
                    min={1}
                    value={samples}
                    onChange={(e) => setSamples(Number(e.target.value) || 16)}
                  />
                </label>
              </div>
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 10 }}>
                <label>
                  宽 (px)
                  <input
                    type="number"
                    value={width}
                    onChange={(e) => setWidth(Number(e.target.value) || 640)}
                  />
                </label>
                <label>
                  高 (px)
                  <input
                    type="number"
                    value={height}
                    onChange={(e) => setHeight(Number(e.target.value) || 360)}
                  />
                </label>
                <label>
                  输出模式
                  <select
                    value={outputMode}
                    onChange={(e) =>
                      setOutputMode(e.target.value === "png_sequence" ? "png_sequence" : "mp4")
                    }
                  >
                    <option value="mp4">直出 MP4</option>
                    <option value="png_sequence">PNG 序列</option>
                  </select>
                </label>
              </div>
            </>
          )}
        </div>

        <div className="modal-actions" style={{ marginTop: 16 }}>
          <button type="button" onClick={onClose} disabled={submitting}>
            取消
          </button>
          <button
            type="button"
            className="primary-button"
            disabled={submitting || (backend === "http_worker" && readyRoutes.length === 0)}
            onClick={() => void handleSubmit()}
          >
            {submitting
              ? "执行中…"
              : backend === "bundle_export"
                ? "导出渲染包"
                : backend === "assemble"
                  ? "开始装配"
                  : "开始提交"}
          </button>
        </div>
      </section>
    </div>
  );
}

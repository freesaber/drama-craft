import { useEffect, useId, useMemo, useState } from "react";
import { api, chooseMedia, errorMessage } from "./api";
import { ui } from "./i18n";
import type {
  ApiProfile,
  GenerationSettings,
  GenerationTier,
  Project,
  ShotManifest,
  WanTaskMode,
} from "./types";
import {
  DEFAULT_GENERATION_POLICY,
  optionsFromProfile,
  providerForRoute,
  providerKeyExpiryStatus,
  routeDisplayName,
} from "./videoWorkflows";

interface Props {
  project: Project;
  episodeDir: string;
  documentPath: string;
  shot: ShotManifest;
  settings: GenerationSettings;
  availableImages: string[];
  availableAudios: string[];
  onClose: () => void;
  onSubmitted: (taskId: string, routeName: string) => void;
  onOpenSettings: () => void;
}

export default function ManualGenerateModal({
  project,
  episodeDir,
  documentPath,
  shot,
  settings,
  availableImages,
  availableAudios,
  onClose,
  onSubmitted,
  onOpenSettings,
}: Props) {
  const titleId = useId();
  const policy = settings.policy ?? DEFAULT_GENERATION_POLICY;
  const routes = useMemo(
    () => settings.profiles.filter((r) => r.modality !== "audio"),
    [settings.profiles],
  );

  const initialRouteId = useMemo(() => {
    if (shot.preferredRoute) {
      const byPref = routes.find(
        (r) => r.id === shot.preferredRoute || r.name === shot.preferredRoute,
      );
      if (byPref) return byPref.id;
    }
    if (policy.primaryRouteId && routes.some((r) => r.id === policy.primaryRouteId)) {
      return policy.primaryRouteId;
    }
    if (settings.activeProfileId && routes.some((r) => r.id === settings.activeProfileId)) {
      return settings.activeProfileId;
    }
    return routes[0]?.id ?? "";
  }, [policy.primaryRouteId, routes, settings.activeProfileId, shot.preferredRoute]);

  const [routeId, setRouteId] = useState(initialRouteId);
  const selectedRoute: ApiProfile | undefined = routes.find((r) => r.id === routeId);
  const selectedProvider = providerForRoute(settings, selectedRoute);
  const selectedProviderExpiry = providerKeyExpiryStatus(
    selectedProvider?.keyExpiresAt,
  );
  const routeOptions = useMemo(() => optionsFromProfile(selectedRoute), [selectedRoute]);

  const [tier, setTier] = useState<GenerationTier>("manual");
  const [resolution, setResolution] = useState(
    routeOptions.resolutions[0] ?? policy.draftResolution,
  );
  const [duration, setDuration] = useState<number>(shot.duration || 10);
  const [taskMode, setTaskMode] = useState<WanTaskMode>(
    shot.taskMode === "first_frame" ? "first_frame" : "reference",
  );
  const [seed, setSeed] = useState<string>(selectedRoute?.defaultSeed ?? "");
  const [prompt, setPrompt] = useState<string>(shot.prompt || "");
  const [imageRefs, setImageRefs] = useState<string[]>(() =>
    shot.imageRefs.length
      ? [...shot.imageRefs]
      : shot.firstFrame
        ? [shot.firstFrame]
        : [],
  );
  const [audioRefs, setAudioRefs] = useState<string[]>([...shot.audioRefs]);
  const [pickImage, setPickImage] = useState("");
  const [pickAudio, setPickAudio] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!selectedRoute) return;
    if (
      routeOptions.resolutions.length &&
      !routeOptions.resolutions.includes(resolution)
    ) {
      setResolution(routeOptions.resolutions[0]);
    }
    if (selectedRoute.type === "autodl" && !seed && selectedRoute.defaultSeed) {
      setSeed(selectedRoute.defaultSeed);
    }
  }, [routeId]);

  const importAndAdd = async (kind: "image" | "audio") => {
    try {
      const picked = await chooseMedia(kind);
      if (!picked) return;
      const saved = await api.importGenerationMedia(
        project.handle,
        documentPath,
        picked,
        shot.id,
        kind === "image" ? "ref_img" : "ref_aud",
      );
      if (kind === "image") {
        setImageRefs((prev) => (prev.includes(saved) ? prev : [...prev, saved]));
      } else {
        setAudioRefs((prev) => (prev.includes(saved) ? prev : [...prev, saved]));
      }
    } catch (e) {
      setError(errorMessage(e));
    }
  };

  const handleSubmit = async (event: React.FormEvent) => {
    event.preventDefault();
    if (!selectedRoute) {
      setError("请先在「模型设置」中添加平台账号和视频模型");
      return;
    }
    if (!prompt.trim()) {
      setError("请填写视频提示词");
      return;
    }
    setSubmitting(true);
    setError("");
    try {
      const parsedSeed =
        selectedRoute.type === "autodl" && seed.trim()
          ? Number.parseInt(seed.trim(), 10)
          : null;
      const result = await api.submitGeneration(project.handle, {
        episode: episodeDir,
        shotId: shot.id,
        routeId: selectedRoute.id,
        tier,
        resolution,
        duration,
        prompt: prompt.trim(),
        seed: Number.isFinite(parsedSeed) ? parsedSeed : null,
        taskMode: selectedRoute.type === "autodl" ? undefined : taskMode,
        imageRefs,
        audioRefs,
      });
      onSubmitted(result.record.taskId, result.routeName);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="modal-backdrop" onClick={() => !submitting && onClose()}>
      <section
        className="modal manual-gen-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        onClick={(event) => event.stopPropagation()}
      >
        <header className="api-list-header">
          <h2 id={titleId}>
            手动生成 · {shot.id} {shot.title}
          </h2>
          <span className="pill">单镜生成</span>
        </header>
        <p className="muted">
          手动提交仅影响本次生成，不受自动确认节点与重试次数限制，结果会保存在该镜历史版本中。
        </p>

        {!routes.length ? (
          <div className="api-empty-callout">
            <p className="muted">尚未添加视频模型。</p>
            <button
              type="button"
              className="primary-button"
              onClick={() => {
                onClose();
                onOpenSettings();
              }}
            >
              前往模型设置
            </button>
          </div>
        ) : (
          <form className="manual-gen-form" onSubmit={(e) => void handleSubmit(e)}>
            {selectedProvider &&
              (selectedProviderExpiry.state === "expired" ||
                selectedProviderExpiry.state === "expiring") && (
                <div className="key-expiry-banner" role="alert">
                  <div className="key-expiry-banner-text">
                    {selectedProviderExpiry.state === "expired"
                      ? `当前平台账号「${selectedProvider.name}」的密钥已于 ${selectedProviderExpiry.date} 过期，提交生成可能会鉴权失败，请先更新密钥。`
                      : selectedProviderExpiry.daysLeft === 0
                        ? `当前平台账号「${selectedProvider.name}」的密钥将于今日（${selectedProviderExpiry.date}）到期，请及时更新。`
                        : `当前平台账号「${selectedProvider.name}」的密钥将于 ${selectedProviderExpiry.daysLeft} 天后（${selectedProviderExpiry.date}）到期。`}
                  </div>
                  <button
                    type="button"
                    onClick={() => {
                      onClose();
                      onOpenSettings();
                    }}
                  >
                    去更新密钥
                  </button>
                </div>
              )}
            <div className="policy-grid">
              <label>
                选择模型
                <select
                  value={routeId}
                  disabled={submitting}
                  onChange={(e) => setRouteId(e.target.value)}
                >
                  {routes.map((route) => (
                    <option key={route.id} value={route.id}>
                      {routeDisplayName(route, providerForRoute(settings, route))}
                      {route.hasAuthorization ? "" : "（未配置密钥）"}
                    </option>
                  ))}
                </select>
              </label>

              <label>
                分辨率
                <select
                  value={resolution}
                  disabled={submitting}
                  onChange={(e) => setResolution(e.target.value)}
                >
                  {routeOptions.resolutions.map((res) => (
                    <option key={res} value={res}>
                      {res}
                    </option>
                  ))}
                  {!routeOptions.resolutions.includes(resolution) && resolution && (
                    <option value={resolution}>{resolution}</option>
                  )}
                </select>
              </label>

              <label>
                画质档位
                <select
                  value={tier}
                  disabled={submitting}
                  onChange={(e) => setTier(e.target.value as GenerationTier)}
                >
                  <option value="manual">手动</option>
                  <option value="draft">低清预览</option>
                  <option value="final">高清成片</option>
                </select>
              </label>

              <label>
                时长（秒，千问支持 -1 自动）
                <input
                  type="number"
                  min={selectedRoute?.type === "qianwen" ? -1 : 1}
                  max={120}
                  value={duration}
                  disabled={submitting}
                  onChange={(e) => setDuration(Number(e.target.value) || 5)}
                />
              </label>

              {selectedRoute?.type !== "autodl" && (
                <label>
                  生成模式
                  <select
                    value={taskMode}
                    disabled={submitting}
                    onChange={(e) => setTaskMode(e.target.value as WanTaskMode)}
                  >
                    <option value="reference">全能参考</option>
                    <option value="first_frame">首尾帧</option>
                  </select>
                </label>
              )}

              {selectedRoute?.type === "autodl" && (
                <label>
                  随机种子（可选）
                  <input
                    value={seed}
                    disabled={submitting}
                    inputMode="numeric"
                    onChange={(e) => setSeed(e.target.value.replace(/[^0-9]/g, ""))}
                  />
                </label>
              )}
            </div>

            <div className="ref-picker-group">
              <div className="ref-picker-header">
                <span>参考图片（{imageRefs.length}）</span>
                <div className="ref-picker-actions">
                  <select
                    value={pickImage}
                    disabled={submitting}
                    onChange={(e) => {
                      const val = e.target.value;
                      if (val && !imageRefs.includes(val)) {
                        setImageRefs((prev) => [...prev, val]);
                      }
                      setPickImage("");
                    }}
                  >
                    <option value="">+ 从项目素材选择…</option>
                    {availableImages.map((img) => (
                      <option key={img} value={img}>
                        {img}
                      </option>
                    ))}
                  </select>
                  <button
                    type="button"
                    disabled={submitting}
                    onClick={() => void importAndAdd("image")}
                  >
                    导入本地图片
                  </button>
                </div>
              </div>
              <div className="ref-chip-list">
                {imageRefs.map((ref, idx) => (
                  <span key={`${ref}-${idx}`} className="ref-chip">
                    @{idx + 1} {ref}
                    <button
                      type="button"
                      disabled={submitting}
                      onClick={() =>
                        setImageRefs((prev) => prev.filter((_, i) => i !== idx))
                      }
                    >
                      ×
                    </button>
                  </span>
                ))}
                {!imageRefs.length && <span className="muted">无参考图片</span>}
              </div>
            </div>

            <div className="ref-picker-group">
              <div className="ref-picker-header">
                <span>参考音频（{audioRefs.length}）</span>
                <div className="ref-picker-actions">
                  <select
                    value={pickAudio}
                    disabled={submitting}
                    onChange={(e) => {
                      const val = e.target.value;
                      if (val && !audioRefs.includes(val)) {
                        setAudioRefs((prev) => [...prev, val]);
                      }
                      setPickAudio("");
                    }}
                  >
                    <option value="">+ 从项目音频选择…</option>
                    {availableAudios.map((aud) => (
                      <option key={aud} value={aud}>
                        {aud}
                      </option>
                    ))}
                  </select>
                  <button
                    type="button"
                    disabled={submitting}
                    onClick={() => void importAndAdd("audio")}
                  >
                    导入本地音频
                  </button>
                </div>
              </div>
              <div className="ref-chip-list">
                {audioRefs.map((ref, idx) => (
                  <span key={`${ref}-${idx}`} className="ref-chip">
                    @音{idx + 1} {ref}
                    <button
                      type="button"
                      disabled={submitting}
                      onClick={() =>
                        setAudioRefs((prev) => prev.filter((_, i) => i !== idx))
                      }
                    >
                      ×
                    </button>
                  </span>
                ))}
                {!audioRefs.length && <span className="muted">无参考音频</span>}
              </div>
            </div>

            <label>
              视频提示词（仅用于本次生成，不修改原分镜）
              <textarea
                rows={7}
                value={prompt}
                disabled={submitting}
                onChange={(e) => setPrompt(e.target.value)}
                required
              />
            </label>

            {error && (
              <p className="warning-text" role="alert">
                {error}
              </p>
            )}

            <div className="modal-actions">
              <button type="button" disabled={submitting} onClick={onClose}>
                {ui.cancel}
              </button>
              <button type="submit" className="primary-button" disabled={submitting}>
                {submitting ? "提交中…" : "提交生成"}
              </button>
            </div>
          </form>
        )}
      </section>
    </div>
  );
}

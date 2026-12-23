import { useEffect, useId, useState } from "react";
import { api, chooseExecutable, errorMessage } from "./api";
import { ui } from "./i18n";
import type {
  ApiConfiguration,
  ApiPlatformType,
  ApiProfile,
  BlenderConfig,
  BlenderInfo,
  ModelCatalog,
  PlatformAccount,
  RenderEngine,
  RouteModality,
} from "./types";

const PLATFORM_OPTIONS: { id: ApiPlatformType; label: string; defaultUrl: string }[] = [
  { id: "autodl", label: "AutoDL", defaultUrl: "https://autodl.art" },
  { id: "qianwen", label: "千问 AI 平台", defaultUrl: "https://maas.qianwenaiapi.com/api/v1" },
  { id: "xiaoyunque", label: "小云雀", defaultUrl: "https://xyq.jianying.com" },
  { id: "custom", label: "通用 HTTP / 自建服务", defaultUrl: "" },
];

const EMPTY_CONFIG: ApiConfiguration = {
  schemaVersion: 3,
  providers: [],
  profiles: [],
  defaultTtsRouteId: "",
  defaultRenderRouteId: "",
};

const EMPTY_BLENDER: BlenderConfig = {
  executablePath: "",
  detectedVersion: "",
  defaultEngine: "workbench",
  previewWidth: 640,
  previewHeight: 360,
  finalWidth: 1920,
  finalHeight: 1080,
  previewSamples: 16,
  finalSamples: 64,
  defaultFps: 24,
  finalOutputMode: "png_sequence",
};

function newId() {
  return crypto.randomUUID();
}

export default function SettingsDialog({
  onClose,
  onSaved,
}: {
  onClose: () => void;
  onSaved: (catalog: ModelCatalog) => void;
}) {
  const titleId = useId();
  const [tab, setTab] = useState<"blender" | "providers" | "routes">("blender");
  const [cfg, setCfg] = useState<ApiConfiguration>(EMPTY_CONFIG);
  const [blenderCfg, setBlenderCfg] = useState<BlenderConfig>(EMPTY_BLENDER);
  const [blenderInfo, setBlenderInfo] = useState<BlenderInfo | null>(null);
  const [tokenEdits, setTokenEdits] = useState<Record<string, string>>({});
  const [revealed, setRevealed] = useState<Record<string, boolean>>({});
  const [balances, setBalances] = useState<Record<string, string>>({});
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");

  useEffect(() => {
    let alive = true;
    void Promise.all([api.apiSettings(), api.preferences()])
      .then(([apiCfg, prefs]) => {
        if (!alive) return;
        setCfg(apiCfg);
        setBlenderCfg(prefs.blender);
        return api.detectBlender(prefs.blender.executablePath).then((info) => {
          if (alive) setBlenderInfo(info);
        });
      })
      .catch((e) => {
        if (alive) setError(errorMessage(e));
      });
    return () => {
      alive = false;
    };
  }, []);

  const runDetect = async (pathOverride?: string) => {
    setError("");
    try {
      const info = await api.detectBlender(pathOverride ?? blenderCfg.executablePath);
      setBlenderInfo(info);
      if (info.found) {
        setBlenderCfg((prev) => ({
          ...prev,
          detectedVersion: info.version,
          executablePath: prev.executablePath || info.executablePath,
        }));
      }
    } catch (e) {
      setError(errorMessage(e));
    }
  };

  const addProvider = () => {
    const id = newId();
    const prov: PlatformAccount = {
      id,
      name: "新平台账号",
      platform: "autodl",
      baseUrl: "https://autodl.art",
      hasAuthorization: false,
      keyExpiresAt: "",
    };
    setCfg((prev) => ({ ...prev, providers: [...prev.providers, prov] }));
  };

  const updateProvider = (id: string, patch: Partial<PlatformAccount>) => {
    setCfg((prev) => ({
      ...prev,
      providers: prev.providers.map((p) => (p.id === id ? { ...p, ...patch } : p)),
    }));
  };

  const removeProvider = (id: string) => {
    setCfg((prev) => ({
      ...prev,
      providers: prev.providers.filter((p) => p.id !== id),
      profiles: prev.profiles.filter((r) => r.providerId !== id),
    }));
  };

  const defaultTtsForProvider = (prov: PlatformAccount) => {
    const base = prov.baseUrl.replace(/\/+$/, "");
    if (prov.platform === "qianwen") {
      return {
        name: "千问 TTS",
        model: "qwen-audio-3.1-tts-plus",
        submitUrl: `${base || "https://maas.qianwenaiapi.com/api/v1"}/services/audio/tts/SpeechSynthesizer`,
        queryUrl: "",
      };
    }
    if (prov.platform === "autodl") {
      return {
        name: "AutoDL IndexTTS2",
        model: "indextts2-v1",
        submitUrl: `${base}/api/v1/comfyui/comfyui_workflow/indextts2-v1`,
        queryUrl: `${base}/api/v1/comfyui/comfyui_workflow/result/{task_id}`,
      };
    }
    return {
      name: "新 TTS 路由",
      model: "",
      submitUrl: "",
      queryUrl: "",
    };
  };

  const addRoute = (modality: RouteModality) => {
    const prov = cfg.providers[0];
    if (!prov) {
      setError("请先在「平台账号」中添加至少一个账号。");
      setTab("providers");
      return;
    }
    const id = newId();
    const ttsPreset = defaultTtsForProvider(prov);
    const profile: ApiProfile = {
      id,
      name: modality === "tts" ? ttsPreset.name : "新云端渲染路由",
      type: prov.platform,
      modality,
      providerId: prov.id,
      model: modality === "tts" ? ttsPreset.model : "",
      submitUrl:
        modality === "tts"
          ? ttsPreset.submitUrl
          : `${prov.baseUrl.replace(/\/+$/, "")}/submit`,
      queryUrl:
        modality === "tts"
          ? ttsPreset.queryUrl
          : `${prov.baseUrl.replace(/\/+$/, "")}/result/{task_id}`,
      hasAuthorization: prov.hasAuthorization,
      notes: "",
      tags: [],
    };
    setCfg((prev) => ({
      ...prev,
      profiles: [...prev.profiles, profile],
      defaultTtsRouteId:
        modality === "tts" && !prev.defaultTtsRouteId ? id : prev.defaultTtsRouteId,
      defaultRenderRouteId:
        modality === "render" && !prev.defaultRenderRouteId ? id : prev.defaultRenderRouteId,
    }));
  };

  const updateRoute = (id: string, patch: Partial<ApiProfile>) => {
    setCfg((prev) => ({
      ...prev,
      profiles: prev.profiles.map((r) => (r.id === id ? { ...r, ...patch } : r)),
    }));
  };

  const removeRoute = (id: string) => {
    setCfg((prev) => ({
      ...prev,
      profiles: prev.profiles.filter((r) => r.id !== id),
      defaultTtsRouteId: prev.defaultTtsRouteId === id ? "" : prev.defaultTtsRouteId,
      defaultRenderRouteId: prev.defaultRenderRouteId === id ? "" : prev.defaultRenderRouteId,
    }));
  };

  const toggleReveal = async (providerId: string) => {
    if (revealed[providerId]) {
      setRevealed((prev) => ({ ...prev, [providerId]: false }));
      return;
    }
    try {
      const value = await api.providerAuthorization(providerId);
      setTokenEdits((prev) => ({
        ...prev,
        [providerId]: prev[providerId] ?? value,
      }));
      setRevealed((prev) => ({ ...prev, [providerId]: true }));
    } catch (e) {
      setError(errorMessage(e));
    }
  };

  const checkBalance = async (providerId: string) => {
    setError("");
    try {
      const res = await api.checkProviderBalance(providerId);
      setBalances((prev) => ({ ...prev, [providerId]: res.balance }));
    } catch (e) {
      setError(errorMessage(e));
    }
  };

  const handleSave = async () => {
    setSaving(true);
    setError("");
    try {
      const catalog = await api.saveStudioSettings(cfg, tokenEdits, blenderCfg);
      setNotice("设置已保存");
      onSaved(catalog);
      onClose();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="modal-backdrop" onMouseDown={() => !saving && onClose()}>
      <section
        className="modal"
        style={{ width: "min(860px, 94vw)", maxHeight: "88vh", overflow: "auto" }}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        onMouseDown={(e) => e.stopPropagation()}
      >
        <button type="button" className="modal-close" onClick={onClose} aria-label="关闭">
          ×
        </button>
        <h2 id={titleId}>工作台设置（Blender 3.6 + 可配置 TTS / 渲染路由）</h2>
        <p className="muted">
          密钥仅保存在本机应用数据目录，不写入项目文件；CLI 与 Codex/反重力 共用此配置（不含明文密钥）。
        </p>

        <div className="mode-switch" style={{ marginBottom: 14 }}>
          <button
            type="button"
            aria-pressed={tab === "blender"}
            onClick={() => setTab("blender")}
          >
            Blender 本地配置
          </button>
          <button
            type="button"
            aria-pressed={tab === "providers"}
            onClick={() => setTab("providers")}
          >
            平台账号 ({cfg.providers.length})
          </button>
          <button
            type="button"
            aria-pressed={tab === "routes"}
            onClick={() => setTab("routes")}
          >
            TTS / 渲染路由 ({cfg.profiles.length})
          </button>
        </div>

        {error && (
          <p className="warning-text" role="alert">
            {error}
          </p>
        )}
        {notice && <p className="muted">{notice}</p>}

        {tab === "blender" && (
          <div style={{ display: "grid", gap: 12 }}>
            <label>
              blender.exe 路径（留空则自动探测，推荐 Blender 3.6 LTS）
              <div className="directory-input">
                <input
                  value={blenderCfg.executablePath}
                  placeholder="自动探测 PATH 与常见安装目录"
                  onChange={(e) =>
                    setBlenderCfg((prev) => ({ ...prev, executablePath: e.target.value }))
                  }
                />
                <button
                  type="button"
                  onClick={() =>
                    void chooseExecutable().then((p) => {
                      if (!p) return;
                      setBlenderCfg((prev) => ({ ...prev, executablePath: p }));
                      void runDetect(p);
                    })
                  }
                >
                  浏览
                </button>
                <button type="button" onClick={() => void runDetect()}>
                  检测版本
                </button>
              </div>
            </label>

            {blenderInfo && (
              <div className={`banner ${blenderInfo.found && !blenderInfo.warning ? "neutral" : "error"}`}>
                <span>
                  {blenderInfo.found
                    ? `已检测到 Blender ${blenderInfo.version}（${blenderInfo.source}）：${blenderInfo.executablePath}`
                    : "未检测到可用 Blender"}
                  {blenderInfo.warning ? ` — ${blenderInfo.warning}` : ""}
                </span>
              </div>
            )}

            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
              <label>
                默认本地预览引擎
                <select
                  value={blenderCfg.defaultEngine}
                  onChange={(e) =>
                    setBlenderCfg((prev) => ({
                      ...prev,
                      defaultEngine: e.target.value as RenderEngine,
                    }))
                  }
                >
                  <option value="workbench">Workbench 白模（老核显/无独显推荐）</option>
                  <option value="eevee">EEVEE 实时渲染</option>
                  <option value="cycles">Cycles 路径追踪</option>
                </select>
              </label>
              <label>
                默认帧率 (fps)
                <input
                  type="number"
                  min={1}
                  max={120}
                  value={blenderCfg.defaultFps}
                  onChange={(e) =>
                    setBlenderCfg((prev) => ({
                      ...prev,
                      defaultFps: Number(e.target.value) || 24,
                    }))
                  }
                />
              </label>
              <label>
                预览分辨率（宽 × 高）
                <div className="inline-actions">
                  <input
                    type="number"
                    value={blenderCfg.previewWidth}
                    onChange={(e) =>
                      setBlenderCfg((prev) => ({
                        ...prev,
                        previewWidth: Number(e.target.value) || 640,
                      }))
                    }
                  />
                  <span>×</span>
                  <input
                    type="number"
                    value={blenderCfg.previewHeight}
                    onChange={(e) =>
                      setBlenderCfg((prev) => ({
                        ...prev,
                        previewHeight: Number(e.target.value) || 360,
                      }))
                    }
                  />
                </div>
              </label>
              <label>
                成品分辨率（宽 × 高）
                <div className="inline-actions">
                  <input
                    type="number"
                    value={blenderCfg.finalWidth}
                    onChange={(e) =>
                      setBlenderCfg((prev) => ({
                        ...prev,
                        finalWidth: Number(e.target.value) || 1920,
                      }))
                    }
                  />
                  <span>×</span>
                  <input
                    type="number"
                    value={blenderCfg.finalHeight}
                    onChange={(e) =>
                      setBlenderCfg((prev) => ({
                        ...prev,
                        finalHeight: Number(e.target.value) || 1080,
                      }))
                    }
                  />
                </div>
              </label>
              <label>
                预览采样 / 成品采样
                <div className="inline-actions">
                  <input
                    type="number"
                    min={1}
                    value={blenderCfg.previewSamples}
                    onChange={(e) =>
                      setBlenderCfg((prev) => ({
                        ...prev,
                        previewSamples: Number(e.target.value) || 16,
                      }))
                    }
                  />
                  <span>/</span>
                  <input
                    type="number"
                    min={1}
                    value={blenderCfg.finalSamples}
                    onChange={(e) =>
                      setBlenderCfg((prev) => ({
                        ...prev,
                        finalSamples: Number(e.target.value) || 64,
                      }))
                    }
                  />
                </div>
              </label>
              <label>
                成品输出方式
                <select
                  value={blenderCfg.finalOutputMode}
                  onChange={(e) =>
                    setBlenderCfg((prev) => ({
                      ...prev,
                      finalOutputMode:
                        e.target.value === "mp4" ? "mp4" : "png_sequence",
                    }))
                  }
                >
                  <option value="png_sequence">PNG 序列 + FFmpeg 封装（防崩更稳）</option>
                  <option value="mp4">直出 MP4</option>
                </select>
              </label>
            </div>
          </div>
        )}

        {tab === "providers" && (
          <div style={{ display: "grid", gap: 12 }}>
            <div className="inline-actions">
              <button type="button" className="primary-button" onClick={addProvider}>
                + 添加平台账号
              </button>
            </div>
            {!cfg.providers.length && (
              <p className="muted">暂无账号。可添加 AutoDL、千问、小云雀或任意自建 HTTP 服务。</p>
            )}
            {cfg.providers.map((prov) => (
              <div key={prov.id} className="asset-card" style={{ display: "grid", gap: 8 }}>
                <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 2fr", gap: 8 }}>
                  <input
                    value={prov.name}
                    placeholder="账号名称"
                    onChange={(e) => updateProvider(prov.id, { name: e.target.value })}
                  />
                  <select
                    value={prov.platform}
                    onChange={(e) => {
                      const nextPlat = e.target.value as ApiPlatformType;
                      const prevPreset = PLATFORM_OPTIONS.find((o) => o.id === prov.platform);
                      const nextPreset = PLATFORM_OPTIONS.find((o) => o.id === nextPlat);
                      const useDefaultUrl =
                        !prov.baseUrl || prov.baseUrl === prevPreset?.defaultUrl;
                      updateProvider(prov.id, {
                        platform: nextPlat,
                        baseUrl: useDefaultUrl ? (nextPreset?.defaultUrl ?? "") : prov.baseUrl,
                      });
                    }}
                  >
                    {PLATFORM_OPTIONS.map((opt) => (
                      <option key={opt.id} value={opt.id}>
                        {opt.label}
                      </option>
                    ))}
                  </select>
                  <input
                    value={prov.baseUrl}
                    placeholder="基础地址（如 https://...）"
                    onChange={(e) => updateProvider(prov.id, { baseUrl: e.target.value })}
                  />
                </div>
                <div className="inline-actions">
                  <input
                    style={{ flex: 1 }}
                    type={revealed[prov.id] ? "text" : "password"}
                    value={tokenEdits[prov.id] ?? ""}
                    placeholder={
                      prov.hasAuthorization
                        ? "密钥已保存（留空则保持不变）"
                        : "粘贴 Authorization / API Key（仅存本机）"
                    }
                    onChange={(e) =>
                      setTokenEdits((prev) => ({ ...prev, [prov.id]: e.target.value }))
                    }
                  />
                  <button type="button" onClick={() => void toggleReveal(prov.id)}>
                    {revealed[prov.id] ? "隐藏" : "查看"}
                  </button>
                  {prov.platform === "xiaoyunque" && (
                    <button type="button" onClick={() => void checkBalance(prov.id)}>
                      {balances[prov.id] ? `积分 ${balances[prov.id]}` : "查积分"}
                    </button>
                  )}
                  <button
                    type="button"
                    className="danger-button"
                    onClick={() => removeProvider(prov.id)}
                  >
                    删除
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}

        {tab === "routes" && (
          <div style={{ display: "grid", gap: 12 }}>
            <div className="inline-actions">
              <button type="button" className="primary-button" onClick={() => addRoute("tts")}>
                + 添加 TTS 路由
              </button>
              <button type="button" onClick={() => addRoute("render")}>
                + 添加云端渲染路由
              </button>
            </div>
            <p className="muted">
              配好账号与路由后，Codex / 反重力 会通过 drama-craft-cli 自动调用（支持千问 TTS、AutoDL、自建 HTTP Worker），无需在客户端手动逐句配音。
            </p>
            {!cfg.profiles.length && <p className="muted">尚未添加任何路由。</p>}
            {cfg.profiles.map((route) => {
              const isDefault =
                (route.modality === "tts" && cfg.defaultTtsRouteId === route.id) ||
                (route.modality === "render" && cfg.defaultRenderRouteId === route.id);
              const pendingAdapter =
                route.type === "xiaoyunque" ||
                (route.type === "qianwen" && route.modality !== "tts");
              return (
                <div key={route.id} className="asset-card" style={{ display: "grid", gap: 8 }}>
                  <div className="inline-actions" style={{ justifyContent: "space-between" }}>
                    <div className="inline-actions">
                      <span className="pill">
                        {route.modality === "tts" ? "TTS 配音" : "云端渲染"}
                      </span>
                      <span className={`pill ${pendingAdapter ? "status-pending" : "status-completed"}`}>
                        {pendingAdapter
                          ? "待对接协议"
                          : route.submitUrl
                            ? "可用"
                            : "待填地址"}
                      </span>
                      <label className="checkbox-label">
                        <input
                          type="checkbox"
                          checked={isDefault}
                          onChange={() =>
                            setCfg((prev) =>
                              route.modality === "tts"
                                ? { ...prev, defaultTtsRouteId: route.id }
                                : { ...prev, defaultRenderRouteId: route.id },
                            )
                          }
                        />
                        默认
                      </label>
                    </div>
                    <button
                      type="button"
                      className="danger-button"
                      onClick={() => removeRoute(route.id)}
                    >
                      删除
                    </button>
                  </div>
                  <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 8 }}>
                    <input
                      value={route.name}
                      placeholder="路由名称"
                      onChange={(e) => updateRoute(route.id, { name: e.target.value })}
                    />
                    <select
                      value={route.providerId}
                      onChange={(e) => {
                        const prov = cfg.providers.find((p) => p.id === e.target.value);
                        if (!prov) return;
                        const patch: Partial<ApiProfile> = {
                          providerId: prov.id,
                          type: prov.platform,
                        };
                        if (route.modality === "tts" && !route.submitUrl) {
                          const preset = defaultTtsForProvider(prov);
                          if (!route.model) patch.model = preset.model;
                          if (preset.submitUrl) patch.submitUrl = preset.submitUrl;
                          if (preset.queryUrl) patch.queryUrl = preset.queryUrl;
                        }
                        updateRoute(route.id, patch);
                      }}
                    >
                      {cfg.providers.map((p) => (
                        <option key={p.id} value={p.id}>
                          {p.name} ({ui.labels.platform(p.platform)})
                        </option>
                      ))}
                    </select>
                    <input
                      value={route.model}
                      placeholder="模型名称（可选）"
                      onChange={(e) => updateRoute(route.id, { model: e.target.value })}
                    />
                  </div>
                  <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
                    <input
                      value={route.submitUrl}
                      placeholder="submitUrl（提交接口）"
                      onChange={(e) => updateRoute(route.id, { submitUrl: e.target.value })}
                    />
                    <input
                      value={route.queryUrl}
                      placeholder="queryUrl（可选，支持 {task_id}）"
                      onChange={(e) => updateRoute(route.id, { queryUrl: e.target.value })}
                    />
                  </div>
                  <input
                    value={route.notes ?? ""}
                    placeholder="备注（供 Codex / 反重力 自动判断该路由用途）"
                    onChange={(e) => updateRoute(route.id, { notes: e.target.value })}
                  />
                </div>
              );
            })}
          </div>
        )}

        <div className="modal-actions" style={{ marginTop: 16 }}>
          <button type="button" onClick={onClose} disabled={saving}>
            取消
          </button>
          <button
            type="button"
            className="primary-button"
            disabled={saving}
            onClick={() => void handleSave()}
          >
            {saving ? "保存中…" : "保存设置"}
          </button>
        </div>
      </section>
    </div>
  );
}

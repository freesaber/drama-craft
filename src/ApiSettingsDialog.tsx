import { useCallback, useEffect, useId, useRef, useState } from "react";
import { api, errorMessage } from "./api";
import { ui } from "./i18n";
import type {
  ApiPlatformType,
  ApiProfile,
  GenerationPolicy,
  GenerationSettings,
  PlatformAccount,
  ProjectVideoModel,
  RouteModality,
} from "./types";
import {
  API_PLATFORM_TYPES,
  AUTODL_AUDIO_PRESETS,
  AUTODL_RESOLUTION_PRESETS,
  DEFAULT_GENERATION_POLICY,
  HAPPYWAN_MODEL_OPTIONS,
  PLATFORM_ENDPOINT_PRESETS,
  PROJECT_VIDEO_MODELS,
  QIANWEN_AUDIO_OPTIONS,
  QIANWEN_PRESETS,
  XIAOYUNQUE_MODEL_OPTIONS,
  XIAOYUNQUE_PRESETS,
  XIAOYUNQUE_RATIO_OPTIONS,
  XIAOYUNQUE_RESOLUTION_TIERS,
  addDaysToIsoDate,
  audioApiProfile,
  autodlApiProfile,
  buildXiaoyunqueResolutionsJson,
  compactResolutionsJson,
  emptyApiProfile,
  emptyPlatformAccount,
  extractXiaoyunqueResolutionMatrix,
  fillEmptyAutodlPreset,
  migrateGenerationSettings,
  providerKeyExpiryStatus,
  qianwenApiProfile,
  tryParseResolutionsJson,
  xiaoyunqueApiProfile,
  type XiaoyunqueRatioOption,
  type XiaoyunqueResolutionTier,
} from "./videoWorkflows";

type EditorTarget<Profile> = {
  action: "add" | "edit" | "delete";
  profile: Profile;
};

interface DialogProps<Settings> {
  busy: boolean;
  onClose: () => void;
  onSaved: (settings: Settings) => void;
}

type ProviderTarget =
  | { action: "add"; provider: PlatformAccount }
  | { action: "edit"; provider: PlatformAccount }
  | { action: "delete"; provider: PlatformAccount };

export function VideoApiDialog({
  busy,
  onClose,
  onSaved,
}: DialogProps<GenerationSettings>) {
  const titleId = useId();
  const deleteTitleId = useId();
  const [settings, setSettings] = useState<GenerationSettings | null>(null);
  const [tab, setTab] = useState<"routes" | "providers">("routes");
  const [modalityFilter, setModalityFilter] = useState<"all" | RouteModality>("all");
  const [pendingDefaultId, setPendingDefaultId] = useState<string | null>(null);
  const [pendingDefaultAudioId, setPendingDefaultAudioId] = useState<string | null>(null);
  const [policyDraft, setPolicyDraft] = useState<GenerationPolicy>(
    DEFAULT_GENERATION_POLICY,
  );
  const [cliPath, setCliPath] = useState<string | null>(null);
  const [dataDir, setDataDir] = useState<string>("");
  const [routeTarget, setRouteTarget] =
    useState<EditorTarget<ApiProfile> | null>(null);
  const [providerTarget, setProviderTarget] = useState<ProviderTarget | null>(
    null,
  );
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [checkingBalanceId, setCheckingBalanceId] = useState<string | null>(
    null,
  );
  const [balances, setBalances] = useState<Record<string, string>>({});
  const addButton = useRef<HTMLButtonElement>(null);
  const disabled = busy || saving;
  const childOpen = routeTarget !== null || providerTarget !== null;

  useEffect(() => {
    let alive = true;
    void api
      .generationSettings()
      .then((raw) => {
        if (!alive) return;
        const migrated = migrateGenerationSettings(raw);
        setSettings(migrated);
        setPolicyDraft(migrated.policy ?? DEFAULT_GENERATION_POLICY);
        if (migrated.providers.length === 0) setTab("providers");
      })
      .catch((reason) => {
        if (alive) setError(errorMessage(reason));
      });
    void api
      .cliExecutablePath()
      .then((value) => {
        if (alive) setCliPath(value);
      })
      .catch(() => {});
    void api
      .preferences()
      .then((prefs) => {
        if (alive) setDataDir(prefs.dataDir ?? "");
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, []);

  const videoRoutes = settings
    ? settings.profiles.filter((p) => p.modality !== "audio")
    : [];
  const audioRoutes = settings
    ? settings.profiles.filter((p) => p.modality === "audio")
    : [];
  const currentDefaultId = settings
    ? settings.activeProfileId || videoRoutes[0]?.id || ""
    : "";
  const selectedDefaultId = pendingDefaultId ?? currentDefaultId;
  const currentDefaultAudioId = settings
    ? settings.policy?.defaultAudioRouteId || audioRoutes[0]?.id || ""
    : "";
  const selectedDefaultAudioId = pendingDefaultAudioId ?? currentDefaultAudioId;

  const persist = useCallback(
    async (
      next: GenerationSettings,
      providerAuthorizations: Record<string, string> = {},
    ) => {
      if (disabled) return false;
      setSaving(true);
      setError("");
      try {
        const saved = migrateGenerationSettings(
          await api.setGenerationSettings(next, providerAuthorizations),
        );
        setSettings(saved);
        setPolicyDraft(saved.policy ?? DEFAULT_GENERATION_POLICY);
        setPendingDefaultId(null);
        setPendingDefaultAudioId(null);
        setRouteTarget(null);
        setProviderTarget(null);
        onSaved(saved);
        return true;
      } catch (reason) {
        setError(errorMessage(reason));
        return false;
      } finally {
        setSaving(false);
      }
    },
    [disabled, onSaved],
  );

  const confirmDefault = async () => {
    if (!settings || disabled) return;
    const savedPolicy = settings.policy ?? DEFAULT_GENERATION_POLICY;
    const guardrailsChanged =
      policyDraft.requireScriptApproval !== savedPolicy.requireScriptApproval ||
      policyDraft.requireUpscaleApproval !== savedPolicy.requireUpscaleApproval ||
      policyDraft.maxDraftAttempts !== savedPolicy.maxDraftAttempts ||
      policyDraft.maxFinalAttempts !== savedPolicy.maxFinalAttempts ||
      policyDraft.maxEpisodeJobs !== savedPolicy.maxEpisodeJobs;
    const videoChanged =
      selectedDefaultId !== currentDefaultId ||
      (selectedDefaultId !== "" &&
        savedPolicy.primaryRouteId !== selectedDefaultId);
    const audioChanged = selectedDefaultAudioId !== currentDefaultAudioId;

    if (!videoChanged && !audioChanged && !guardrailsChanged) {
      onClose();
      return;
    }
    if (
      await persist({
        ...settings,
        activeProfileId: selectedDefaultId,
        policy: {
          ...policyDraft,
          primaryRouteId: selectedDefaultId,
          defaultAudioRouteId: selectedDefaultAudioId,
        },
      })
    ) {
      onClose();
    }
  };

  const checkBalance = async (providerId: string) => {
    setCheckingBalanceId(providerId);
    setError("");
    try {
      const result = await api.checkProviderBalance(providerId);
      setBalances((current) => ({
        ...current,
        [providerId]: result.balance,
      }));
    } catch (reason) {
      setError(errorMessage(reason));
    } finally {
      setCheckingBalanceId(null);
    }
  };

  const closeChild = () => {
    if (saving) return;
    setRouteTarget(null);
    setProviderTarget(null);
    setError("");
  };

  const visibleRoutes = settings
    ? modalityFilter === "all"
      ? settings.profiles
      : modalityFilter === "audio"
        ? audioRoutes
        : videoRoutes
    : [];

  const routeDeletion =
    routeTarget?.action === "delete" && settings
      ? settings.profiles.filter((item) => item.id !== routeTarget.profile.id)
      : null;

  const remainingVideoRoutes = routeDeletion
    ? routeDeletion.filter((item) => item.modality !== "audio")
    : [];

  const deletingRouteDefault =
    routeTarget?.action === "delete" &&
    routeTarget.profile.modality !== "audio" &&
    routeTarget.profile.id === currentDefaultId;

  const replacementRoute = remainingVideoRoutes[0];

  const providerDependencyCount =
    providerTarget?.action === "delete" && settings
      ? settings.profiles.filter(
          (item) => item.providerId === providerTarget.provider.id,
        ).length
      : 0;

  const formatFamilies = (profile: ApiProfile) => {
    const list = profile.modelFamilies ?? [];
    if (!list.length) return "通用";
    return list
      .map(
        (family) =>
          PROJECT_VIDEO_MODELS.find((m) => m.id === family)?.shortLabel ??
          family,
      )
      .join(" / ");
  };

  const expiringProviders = (settings?.providers ?? [])
    .map((provider) => ({
      provider,
      expiry: providerKeyExpiryStatus(provider.keyExpiresAt),
    }))
    .filter(
      (item): item is {
        provider: PlatformAccount;
        expiry:
          | { state: "expired"; date: string; daysOverdue: number }
          | { state: "expiring"; date: string; daysLeft: number };
      } => item.expiry.state === "expired" || item.expiry.state === "expiring",
    );

  const formatProviderCell = (profile: ApiProfile) => {
    const provider = settings?.providers.find(
      (item) => item.id === profile.providerId,
    );
    const platformName =
      API_PLATFORM_TYPES.find((item) => item.id === profile.type)?.label ??
      profile.type;
    if (!provider) return platformName;
    return provider.hasAuthorization
      ? `${provider.name}（${platformName}）`
      : `${provider.name}（${platformName} · 未配置密钥）`;
  };

  return (
    <>
      <div
        className="modal-backdrop"
        onClick={() => {
          if (!saving && !childOpen) onClose();
        }}
      >
        <section
          className="modal api-list-modal"
          role="dialog"
          aria-modal={!childOpen}
          aria-labelledby={titleId}
          inert={childOpen}
          onClick={(event) => event.stopPropagation()}
          onKeyDown={(event) => {
            if (event.key === "Escape" && !saving) onClose();
          }}
        >
          <header className="api-list-header">
            <h2 id={titleId}>模型设置</h2>
            <div className="api-header-actions">
              <div className="mode-switch" role="tablist">
                <button
                  type="button"
                  role="tab"
                  aria-selected={tab === "routes"}
                  aria-pressed={tab === "routes"}
                  onClick={() => {
                    setError("");
                    setTab("routes");
                  }}
                >
                  {ui.apiProfiles.routesTab}
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={tab === "providers"}
                  aria-pressed={tab === "providers"}
                  onClick={() => {
                    setError("");
                    setTab("providers");
                  }}
                >
                  {ui.apiProfiles.providersTab}
                </button>
              </div>
              <button
                ref={addButton}
                type="button"
                className="primary-button"
                disabled={disabled || !settings}
                onClick={() => {
                  setError("");
                  if (tab === "providers") {
                    setProviderTarget({
                      action: "add",
                      provider: emptyPlatformAccount(
                        crypto.randomUUID(),
                        "xiaoyunque",
                      ),
                    });
                    return;
                  }
                  const preferredProvider = settings?.providers[0];
                  if (!preferredProvider) {
                    setTab("providers");
                    setProviderTarget({
                      action: "add",
                      provider: emptyPlatformAccount(
                        crypto.randomUUID(),
                        "xiaoyunque",
                      ),
                    });
                    return;
                  }
                  setRouteTarget({
                    action: "add",
                    profile:
                      modalityFilter === "audio"
                        ? audioApiProfile(
                            crypto.randomUUID(),
                            "",
                            preferredProvider.platform,
                            preferredProvider.id,
                            preferredProvider.baseUrl,
                          )
                        : {
                            ...emptyApiProfile(
                              crypto.randomUUID(),
                              "",
                              preferredProvider.platform,
                              [],
                              preferredProvider.id,
                              preferredProvider.baseUrl,
                            ),
                            modality: "video",
                          },
                  });
                }}
              >
                {tab === "providers"
                  ? ui.apiProfiles.addProvider
                  : ui.apiProfiles.add}
              </button>
            </div>
          </header>

          {expiringProviders.length > 0 && (
            <div className="key-expiry-banner" role="alert">
              <div className="key-expiry-banner-text">
                {expiringProviders.map(({ provider, expiry }) => (
                  <div key={provider.id}>
                    {expiry.state === "expired"
                      ? `平台账号「${provider.name}」的密钥已于 ${expiry.date} 过期，调用接口会失败，请前往平台重新生成并更新密钥。`
                      : expiry.daysLeft === 0
                        ? `平台账号「${provider.name}」的密钥将于今日（${expiry.date}）到期，请及时更新。`
                        : `平台账号「${provider.name}」的密钥将于 ${expiry.daysLeft} 天后（${expiry.date}）到期，请及时更新。`}
                  </div>
                ))}
              </div>
              {tab !== "providers" && (
                <button
                  type="button"
                  onClick={() => {
                    setError("");
                    setTab("providers");
                  }}
                >
                  前往更新
                </button>
              )}
            </div>
          )}

          {tab === "routes" ? (
            <>
              <div className="route-filter-bar">
                <p className="api-list-hint">
                  管理视频与配音模型，可直接点选默认视频模型和默认配音模型。
                </p>
                <div className="mode-switch">
                  <button
                    type="button"
                    aria-pressed={modalityFilter === "all"}
                    onClick={() => setModalityFilter("all")}
                  >
                    全部 ({settings?.profiles.length ?? 0})
                  </button>
                  <button
                    type="button"
                    aria-pressed={modalityFilter === "video"}
                    onClick={() => setModalityFilter("video")}
                  >
                    视频 ({videoRoutes.length})
                  </button>
                  <button
                    type="button"
                    aria-pressed={modalityFilter === "audio"}
                    onClick={() => setModalityFilter("audio")}
                  >
                    音频 ({audioRoutes.length})
                  </button>
                </div>
              </div>
              {settings?.providers.length === 0 ? (
                <div className="api-empty-callout">
                  <p className="muted">{ui.apiProfiles.noProviders}</p>
                  <button
                    type="button"
                    className="primary-button"
                    onClick={() => setTab("providers")}
                  >
                    {ui.apiProfiles.goAddProvider}
                  </button>
                </div>
              ) : visibleRoutes.length ? (
                <div className="api-list-table">
                  <table>
                    <thead>
                      <tr>
                        <th scope="col">{ui.apiProfiles.defaultColumn}</th>
                        <th scope="col">{ui.generation.profileName}</th>
                        <th scope="col">类型</th>
                        <th scope="col">{ui.apiProfiles.providerColumn}</th>
                        <th scope="col">{ui.apiProfiles.modelColumn}</th>
                        <th scope="col">{ui.apiProfiles.actions}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {visibleRoutes.map((profile) => {
                        const isAudio = profile.modality === "audio";
                        const pendingAudioProtocol =
                          isAudio && profile.type !== "autodl";
                        return (
                          <tr key={profile.id}>
                            <td>
                              {isAudio ? (
                                <input
                                  type="radio"
                                  name={`${titleId}-audio`}
                                  aria-label={`设为默认配音：${profile.name}`}
                                  checked={profile.id === selectedDefaultAudioId}
                                  disabled={disabled}
                                  onChange={() =>
                                    setPendingDefaultAudioId(profile.id)
                                  }
                                />
                              ) : (
                                <input
                                  type="radio"
                                  name={`${titleId}-video`}
                                  aria-label={ui.apiProfiles.setDefault(
                                    profile.name,
                                  )}
                                  checked={profile.id === selectedDefaultId}
                                  disabled={disabled}
                                  onChange={() =>
                                    setPendingDefaultId(profile.id)
                                  }
                                />
                              )}
                            </td>
                            <th scope="row">
                              <div>{profile.name}</div>
                              {profile.notes && (
                                <small className="muted">{profile.notes}</small>
                              )}
                            </th>
                            <td>
                              <span
                                className={`pill${isAudio ? " tier-final" : ""}`}
                              >
                                {isAudio ? "音频" : "视频"}
                              </span>
                              {!isAudio && (
                                <div className="muted" style={{ fontSize: 11 }}>
                                  {formatFamilies(profile)}
                                </div>
                              )}
                              {pendingAudioProtocol && (
                                <div className="muted" style={{ fontSize: 11 }}>
                                  暂不支持直接生成
                                </div>
                              )}
                            </td>
                            <td>{formatProviderCell(profile)}</td>
                            <td>
                              {profile.model ||
                                (profile.submitUrl
                                  ? profile.submitUrl.split("/").filter(Boolean).at(-1)
                                  : "工作流")}
                            </td>
                            <td>
                              <div className="api-profile-actions">
                                <button
                                  type="button"
                                  disabled={disabled}
                                  onClick={() => {
                                    setError("");
                                    setRouteTarget({
                                      action: "edit",
                                      profile,
                                    });
                                  }}
                                >
                                  {ui.apiProfiles.edit}
                                </button>
                                <button
                                  type="button"
                                  className="danger-button"
                                  disabled={disabled}
                                  onClick={() => {
                                    setError("");
                                    setRouteTarget({
                                      action: "delete",
                                      profile,
                                    });
                                  }}
                                >
                                  {ui.apiProfiles.delete}
                                </button>
                              </div>
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              ) : (
                <p className="muted">
                  {settings ? ui.apiProfiles.noMatchingRoutes : !error && ui.busy}
                </p>
              )}
              <details className="cli-info-box guardrails-box">
                <summary>
                  安全限制与命令行（
                  {[
                    policyDraft.requireScriptApproval && "确认剧本",
                    policyDraft.requireUpscaleApproval && "确认低清",
                  ]
                    .filter(Boolean)
                    .join(" + ") || "自动放行"}
                  {" · "}低清最多 {policyDraft.maxDraftAttempts} 次 / 高清最多{" "}
                  {policyDraft.maxFinalAttempts} 次 / 单集上限{" "}
                  {policyDraft.maxEpisodeJobs} 次）
                </summary>
                <div className="guardrails-body">
                  <div className="api-editor-toggles">
                    <label className="checkbox-label">
                      <input
                        type="checkbox"
                        checked={policyDraft.requireScriptApproval}
                        disabled={disabled}
                        onChange={(event) =>
                          setPolicyDraft({
                            ...policyDraft,
                            requireScriptApproval: event.target.checked,
                          })
                        }
                      />
                      自动生成视频前，需先确认剧本
                    </label>
                    <label className="checkbox-label">
                      <input
                        type="checkbox"
                        checked={policyDraft.requireUpscaleApproval}
                        disabled={disabled}
                        onChange={(event) =>
                          setPolicyDraft({
                            ...policyDraft,
                            requireUpscaleApproval: event.target.checked,
                          })
                        }
                      />
                      自动生成高清前，需先确认低清效果
                    </label>
                  </div>
                  <div className="guardrails-limits">
                    <label className="guardrails-limit-item">
                      <span>单镜低清最多重试</span>
                      <input
                        type="number"
                        min={1}
                        max={50}
                        value={policyDraft.maxDraftAttempts}
                        disabled={disabled}
                        onChange={(event) =>
                          setPolicyDraft({
                            ...policyDraft,
                            maxDraftAttempts: Math.max(
                              1,
                              Number(event.target.value) || 1,
                            ),
                          })
                        }
                      />
                    </label>
                    <label className="guardrails-limit-item">
                      <span>单镜高清最多重试</span>
                      <input
                        type="number"
                        min={1}
                        max={50}
                        value={policyDraft.maxFinalAttempts}
                        disabled={disabled}
                        onChange={(event) =>
                          setPolicyDraft({
                            ...policyDraft,
                            maxFinalAttempts: Math.max(
                              1,
                              Number(event.target.value) || 1,
                            ),
                          })
                        }
                      />
                    </label>
                    <label className="guardrails-limit-item">
                      <span>单集最多生成次数</span>
                      <input
                        type="number"
                        min={1}
                        max={1000}
                        value={policyDraft.maxEpisodeJobs}
                        disabled={disabled}
                        onChange={(event) =>
                          setPolicyDraft({
                            ...policyDraft,
                            maxEpisodeJobs: Math.max(
                              1,
                              Number(event.target.value) || 1,
                            ),
                          })
                        }
                      />
                    </label>
                  </div>
                  <div className="cli-info-body">
                    <div className="cli-info-row">
                      <span>命令行工具：</span>
                      <code>{cliPath ?? "未检测到命令行工具"}</code>
                      {cliPath && (
                        <button
                          type="button"
                          onClick={() =>
                            void navigator.clipboard.writeText(cliPath)
                          }
                        >
                          复制
                        </button>
                      )}
                    </div>
                    {dataDir && (
                      <div className="cli-info-row">
                        <span>数据目录：</span>
                        <code>{dataDir}</code>
                      </div>
                    )}
                  </div>
                </div>
              </details>
            </>
          ) : (
            <>
              <p className="api-list-hint">
                {ui.apiProfiles.providersTabHint}
              </p>
              {settings?.providers.length ? (
                <div className="api-list-table">
                  <table>
                    <thead>
                      <tr>
                        <th scope="col">{ui.apiProfiles.providerName}</th>
                        <th scope="col">{ui.apiProfiles.providerPlatform}</th>
                        <th scope="col">{ui.apiProfiles.providerBaseUrl}</th>
                        <th scope="col">{ui.apiProfiles.tokenColumn}</th>
                        <th scope="col">{ui.apiProfiles.providerRoutesCount}</th>
                        <th scope="col">{ui.apiProfiles.actions}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {settings.providers.map((provider) => {
                        const routeCount = settings.profiles.filter(
                          (item) => item.providerId === provider.id,
                        ).length;
                        const expiry = providerKeyExpiryStatus(
                          provider.keyExpiresAt,
                        );
                        return (
                          <tr key={provider.id}>
                            <th scope="row">{provider.name}</th>
                            <td>
                              {API_PLATFORM_TYPES.find(
                                (item) => item.id === provider.platform,
                              )?.label ?? provider.platform}
                            </td>
                            <td>{provider.baseUrl}</td>
                            <td
                              className={
                                provider.hasAuthorization
                                  ? "token-saved"
                                  : "muted"
                              }
                            >
                              {provider.hasAuthorization
                                ? ui.apiProfiles.tokenSaved
                                : ui.apiProfiles.tokenMissing}
                              {balances[provider.id] !== undefined && (
                                <span className="api-family-badge">
                                  {" "}
                                  {ui.apiProfiles.balanceResult(
                                    balances[provider.id],
                                  )}
                                </span>
                              )}
                              {expiry.state === "expired" && (
                                <div className="expiry-badge expiry-badge-expired">
                                  已过期（{expiry.date}）
                                </div>
                              )}
                              {expiry.state === "expiring" && (
                                <div className="expiry-badge expiry-badge-expiring">
                                  {expiry.daysLeft === 0
                                    ? `今日到期（${expiry.date}）`
                                    : `${expiry.daysLeft} 天后到期（${expiry.date}）`}
                                </div>
                              )}
                              {expiry.state === "valid" && (
                                <div className="muted" style={{ fontSize: 11 }}>
                                  {expiry.date} 到期
                                </div>
                              )}
                            </td>
                            <td>{routeCount}</td>
                            <td>
                              <div className="api-profile-actions">
                                {provider.platform === "xiaoyunque" && (
                                  <button
                                    type="button"
                                    disabled={
                                      disabled ||
                                      !provider.hasAuthorization ||
                                      checkingBalanceId !== null
                                    }
                                    onClick={() =>
                                      void checkBalance(provider.id)
                                    }
                                  >
                                    {checkingBalanceId === provider.id
                                      ? ui.apiProfiles.checkingBalance
                                      : ui.apiProfiles.checkBalance}
                                  </button>
                                )}
                                <button
                                  type="button"
                                  disabled={disabled}
                                  onClick={() => {
                                    setError("");
                                    setProviderTarget({
                                      action: "edit",
                                      provider,
                                    });
                                  }}
                                >
                                  {ui.apiProfiles.edit}
                                </button>
                                <button
                                  type="button"
                                  className="danger-button"
                                  disabled={disabled}
                                  onClick={() => {
                                    setError("");
                                    setProviderTarget({
                                      action: "delete",
                                      provider,
                                    });
                                  }}
                                >
                                  {ui.apiProfiles.delete}
                                </button>
                              </div>
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              ) : (
                <p className="muted">
                  {settings ? ui.apiProfiles.noProviders : !error && ui.busy}
                </p>
              )}
            </>
          )}

          {!childOpen && error && (
            <p className="warning-text" role="alert">
              {error}
            </p>
          )}
          <div className="modal-actions">
            <button type="button" disabled={saving} onClick={onClose}>
              {ui.cancel}
            </button>
            <button
              type="button"
              className="primary-button"
              disabled={disabled || !settings}
              onClick={() => void confirmDefault()}
            >
              {saving ? ui.busy : ui.apiProfiles.confirm}
            </button>
          </div>
        </section>
      </div>

      {settings && providerTarget && providerTarget.action !== "delete" && (
        <PlatformAccountEditor
          target={providerTarget}
          routeCount={
            settings.profiles.filter(
              (item) => item.providerId === providerTarget.provider.id,
            ).length
          }
          disabled={disabled}
          saving={saving}
          error={error}
          onClose={closeChild}
          onSave={(provider, token) => {
            const nextProviders =
              providerTarget.action === "add"
                ? [...settings.providers, provider]
                : settings.providers.map((item) =>
                    item.id === provider.id ? provider : item,
                  );
            const nextProfiles = settings.profiles.map((item) =>
              item.providerId === provider.id
                ? { ...item, type: provider.platform }
                : item,
            );
            void persist(
              { ...settings, providers: nextProviders, profiles: nextProfiles },
              token === undefined ? {} : { [provider.id]: token },
            );
          }}
        />
      )}

      {settings && providerTarget?.action === "delete" && (
        <div className="modal-backdrop api-child-backdrop" onClick={closeChild}>
          <section
            className="modal confirmation-modal"
            role="alertdialog"
            aria-modal="true"
            aria-labelledby={deleteTitleId}
            onClick={(event) => event.stopPropagation()}
            onKeyDown={(event) => {
              if (event.key === "Escape") closeChild();
            }}
          >
            <h2 id={deleteTitleId}>{ui.apiProfiles.deleteProviderTitle}</h2>
            <p>
              {ui.apiProfiles.deleteProviderHint(providerTarget.provider.name)}
            </p>
            {providerDependencyCount > 0 && (
              <p className="warning-text">
                {ui.apiProfiles.providerInUse(providerDependencyCount)}
              </p>
            )}
            {error && (
              <p className="warning-text" role="alert">
                {error}
              </p>
            )}
            <div className="modal-actions">
              <button
                type="button"
                autoFocus
                disabled={saving}
                onClick={closeChild}
              >
                {ui.cancel}
              </button>
              <button
                type="button"
                className="danger-button"
                disabled={disabled || providerDependencyCount > 0}
                onClick={() =>
                  void persist({
                    ...settings,
                    providers: settings.providers.filter(
                      (item) => item.id !== providerTarget.provider.id,
                    ),
                  })
                }
              >
                {saving ? ui.busy : ui.apiProfiles.delete}
              </button>
            </div>
          </section>
        </div>
      )}

      {settings && routeTarget && routeTarget.action !== "delete" && (
        <ModelRouteEditor
          target={routeTarget}
          providers={settings.providers}
          defaultModel="seedance"
          disabled={disabled}
          saving={saving}
          error={error}
          onClose={closeChild}
          onSave={(profile) => {
            const nextProfiles =
              routeTarget.action === "add"
                ? [...settings.profiles, profile]
                : settings.profiles.map((item) =>
                    item.id === profile.id ? profile : item,
                  );
            const nextVideoProfiles = nextProfiles.filter(
              (item) => item.modality !== "audio",
            );
            const isVideo = profile.modality !== "audio";
            const nextActiveIds = { ...(settings.activeProfileIds ?? {}) };
            for (const [family, id] of Object.entries(nextActiveIds)) {
              if (id !== profile.id) continue;
              const stillMatches =
                isVideo &&
                profile.modelFamilies.some(
                  (itemFamily) =>
                    itemFamily.toLowerCase() === family.toLowerCase(),
                );
              if (stillMatches) continue;
              const replacement = nextVideoProfiles.find((item) =>
                item.modelFamilies.some(
                  (itemFamily) =>
                    itemFamily.toLowerCase() === family.toLowerCase(),
                ),
              );
              if (replacement) nextActiveIds[family] = replacement.id;
              else delete nextActiveIds[family];
            }
            if (isVideo) {
              for (const family of profile.modelFamilies) {
                if (!nextActiveIds[family]) nextActiveIds[family] = profile.id;
              }
            }
            const currentActiveIsVideo = nextVideoProfiles.some(
              (item) => item.id === settings.activeProfileId,
            );
            const nextActiveProfileId = currentActiveIsVideo
              ? settings.activeProfileId
              : isVideo
                ? profile.id
                : (nextVideoProfiles[0]?.id ?? "");
            void persist({
              ...settings,
              profiles: nextProfiles,
              activeProfileId: nextActiveProfileId,
              activeProfileIds: nextActiveIds,
              policy: {
                ...policyDraft,
                primaryRouteId: nextActiveProfileId,
              },
            });
          }}
        />
      )}

      {settings && routeTarget?.action === "delete" && routeDeletion && (
        <div className="modal-backdrop api-child-backdrop" onClick={closeChild}>
          <section
            className="modal confirmation-modal"
            role="alertdialog"
            aria-modal="true"
            aria-labelledby={deleteTitleId}
            onClick={(event) => event.stopPropagation()}
            onKeyDown={(event) => {
              if (event.key === "Escape") closeChild();
            }}
          >
            <h2 id={deleteTitleId}>{ui.apiProfiles.deleteTitle}</h2>
            <p>{ui.apiProfiles.deleteHint(routeTarget.profile.name)}</p>
            {deletingRouteDefault && replacementRoute && (
              <p>{ui.apiProfiles.replacementHint(replacementRoute.name)}</p>
            )}
            {error && (
              <p className="warning-text" role="alert">
                {error}
              </p>
            )}
            <div className="modal-actions">
              <button
                type="button"
                autoFocus
                disabled={saving}
                onClick={closeChild}
              >
                {ui.cancel}
              </button>
              <button
                type="button"
                className="danger-button"
                disabled={disabled}
                onClick={() => {
                  const nextActiveIds = {
                    ...(settings.activeProfileIds ?? {}),
                  };
                  for (const [family, id] of Object.entries(nextActiveIds)) {
                    if (id === routeTarget.profile.id) {
                      const nextForFamily = remainingVideoRoutes.find((item) =>
                        item.modelFamilies.some(
                          (itemFamily) =>
                            itemFamily.toLowerCase() === family.toLowerCase(),
                        ),
                      );
                      if (nextForFamily) nextActiveIds[family] = nextForFamily.id;
                      else delete nextActiveIds[family];
                    }
                  }
                  const nextActiveProfileId =
                    settings.activeProfileId === routeTarget.profile.id
                      ? (replacementRoute?.id ?? "")
                      : settings.activeProfileId;
                  void persist({
                    ...settings,
                    profiles: routeDeletion,
                    activeProfileId: nextActiveProfileId,
                    activeProfileIds: nextActiveIds,
                    policy: {
                      ...policyDraft,
                      primaryRouteId: nextActiveProfileId,
                    },
                  });
                }}
              >
                {saving ? ui.busy : ui.apiProfiles.delete}
              </button>
            </div>
          </section>
        </div>
      )}
    </>
  );
}

function PlatformAccountEditor({
  target,
  routeCount,
  disabled,
  saving,
  error,
  onClose,
  onSave,
}: {
  target: Exclude<ProviderTarget, { action: "delete" }>;
  routeCount: number;
  disabled: boolean;
  saving: boolean;
  error: string;
  onClose: () => void;
  onSave: (provider: PlatformAccount, token: string | undefined) => void;
}) {
  const titleId = useId();
  const tokenId = useId();
  const adding = target.action === "add";
  const [provider, setProvider] = useState<PlatformAccount>(target.provider);
  const [tokenDraft, setTokenDraft] = useState<string>();
  const [loadedToken, setLoadedToken] = useState<string>();
  const [showToken, setShowToken] = useState(false);
  const [readingToken, setReadingToken] = useState(false);
  const [tokenError, setTokenError] = useState("");
  const token = tokenDraft ?? loadedToken;
  const tokenLocked = provider.hasAuthorization && token === undefined;
  const presets = PLATFORM_ENDPOINT_PRESETS[provider.platform];

  const toggleToken = async () => {
    if (showToken) {
      setShowToken(false);
      return;
    }
    if (tokenLocked) {
      setReadingToken(true);
      setTokenError("");
      try {
        setLoadedToken(await api.generationAuthorization(provider.id));
      } catch (reason) {
        setTokenError(errorMessage(reason));
        return;
      } finally {
        setReadingToken(false);
      }
    }
    setShowToken(true);
  };

  return (
    <div className="modal-backdrop api-child-backdrop" onClick={onClose}>
      <section
        className="modal api-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        onClick={(event) => event.stopPropagation()}
        onKeyDown={(event) => {
          if (event.key === "Escape") onClose();
        }}
      >
        <h2 id={titleId}>
          {adding
            ? ui.apiProfiles.addProvider
            : ui.apiProfiles.editProvider}
        </h2>
        <form
          className="api-compact-form"
          onSubmit={(event) => {
            event.preventDefault();
            onSave(provider, tokenDraft);
          }}
        >
          <div className="api-form-grid-2">
            <label className="api-form-row">
              <span className="api-form-label">
                {ui.apiProfiles.providerPlatform}
              </span>
              <select
                value={provider.platform}
                disabled={disabled || (!adding && routeCount > 0)}
                onChange={(event) => {
                  const nextPlatform = event.target.value as ApiPlatformType;
                  setProvider((current) => ({
                    ...emptyPlatformAccount(current.id, nextPlatform),
                    hasAuthorization: current.hasAuthorization,
                  }));
                }}
              >
                {API_PLATFORM_TYPES.map((item) => (
                  <option key={item.id} value={item.id}>
                    {item.label}
                  </option>
                ))}
              </select>
            </label>
            {presets.length > 1 ? (
              <label className="api-form-row">
                <span className="api-form-label">
                  {ui.apiProfiles.providerPreset}
                </span>
                <select
                  value={provider.billingMode ?? presets[0].billingMode}
                  disabled={disabled}
                  onChange={(event) => {
                    const chosen = presets.find(
                      (p) => p.billingMode === event.target.value,
                    );
                    if (chosen) {
                      setProvider((current) => ({
                        ...current,
                        billingMode: chosen.billingMode,
                        baseUrl: chosen.baseUrl,
                      }));
                    }
                  }}
                >
                  {presets.map((preset) => (
                    <option key={preset.id} value={preset.billingMode}>
                      {preset.label}
                    </option>
                  ))}
                </select>
              </label>
            ) : (
              <label className="api-form-row">
                <span className="api-form-label">
                  {ui.apiProfiles.providerName}
                </span>
                <input
                  autoFocus
                  value={provider.name}
                  required
                  disabled={disabled}
                  onChange={(event) =>
                    setProvider({ ...provider, name: event.target.value })
                  }
                />
              </label>
            )}
          </div>
          {presets.length > 1 && (
            <label className="api-form-row">
              <span className="api-form-label">
                {ui.apiProfiles.providerName}
              </span>
              <input
                autoFocus
                value={provider.name}
                required
                disabled={disabled}
                onChange={(event) =>
                  setProvider({ ...provider, name: event.target.value })
                }
              />
            </label>
          )}
          <div className="api-form-row-block">
            <label className="api-form-row">
              <span className="api-form-label">
                {ui.apiProfiles.providerBaseUrl}
              </span>
              <input
                value={provider.baseUrl}
                required
                disabled={disabled}
                spellCheck={false}
                onChange={(event) =>
                  setProvider({ ...provider, baseUrl: event.target.value })
                }
              />
            </label>
            <small className="api-form-hint">
              {ui.apiProfiles.providerBaseUrlHint}
            </small>
          </div>
          <div className="api-form-row-block">
            <div className="api-form-row">
              <label className="api-form-label" htmlFor={tokenId}>
                {provider.platform === "qianwen"
                  ? "API Key"
                  : provider.platform === "xiaoyunque"
                    ? "Access Key"
                    : "密钥"}
              </label>
              <div className="secret-input">
                <input
                  id={tokenId}
                  type={showToken ? "text" : "password"}
                  value={tokenLocked ? "••••••••••••••••" : (token ?? "")}
                  readOnly={tokenLocked}
                  disabled={disabled || readingToken}
                  onChange={(event) => setTokenDraft(event.target.value)}
                  placeholder={
                    provider.platform === "qianwen"
                      ? ui.generation.qianwenAuthorizationPlaceholder
                      : provider.platform === "xiaoyunque"
                        ? ui.generation.xiaoyunqueAuthorizationPlaceholder
                        : ui.generation.authorizationPlaceholder
                  }
                  autoComplete="new-password"
                />
                <button
                  type="button"
                  disabled={disabled || readingToken}
                  onClick={() => void toggleToken()}
                >
                  {showToken ? ui.generation.hideToken : ui.generation.showToken}
                </button>
              </div>
            </div>
            <small className="api-form-hint">
              {provider.platform === "qianwen"
                ? ui.generation.qianwenAuthorizationHint
                : provider.platform === "xiaoyunque"
                  ? ui.generation.xiaoyunqueAuthorizationHint
                  : ui.generation.authorizationHint}
            </small>
          </div>
          {provider.platform === "xiaoyunque" && (
            <div className="api-form-row-block">
              <div className="api-form-row">
                <span className="api-form-label">密钥有效期</span>
                <div className="key-expiry-bar">
                  <input
                    type="date"
                    aria-label={ui.apiProfiles.xiaoyunqueKeyExpiry}
                    value={provider.keyExpiresAt ?? ""}
                    disabled={disabled}
                    onChange={(event) =>
                      setProvider({
                        ...provider,
                        keyExpiresAt: event.target.value,
                      })
                    }
                  />
                  <div className="key-expiry-presets">
                    {[7, 30, 90, 365].map((days) => (
                      <button
                        key={days}
                        type="button"
                        disabled={disabled}
                        onClick={() =>
                          setProvider({
                            ...provider,
                            keyExpiresAt: addDaysToIsoDate(days),
                          })
                        }
                      >
                        {days} 天
                      </button>
                    ))}
                    {provider.keyExpiresAt && (
                      <button
                        type="button"
                        disabled={disabled}
                        onClick={() =>
                          setProvider({ ...provider, keyExpiresAt: "" })
                        }
                      >
                        清除
                      </button>
                    )}
                  </div>
                </div>
              </div>
              <small className="api-form-hint">
                {ui.apiProfiles.xiaoyunqueKeyExpiryHint}
              </small>
            </div>
          )}
          {(error || tokenError) && (
            <p className="warning-text" role="alert">
              {error || tokenError}
            </p>
          )}
          <div className="modal-actions">
            <button type="button" disabled={saving} onClick={onClose}>
              {ui.cancel}
            </button>
            <button
              type="submit"
              className="primary-button"
              disabled={
                disabled ||
                readingToken ||
                !provider.name.trim() ||
                !provider.baseUrl.trim()
              }
            >
              {saving ? ui.busy : ui.save}
            </button>
          </div>
        </form>
      </section>
    </div>
  );
}

function ModelNameCombobox({
  value,
  options,
  placeholder,
  disabled,
  required,
  onChange,
}: {
  value: string;
  options: readonly string[];
  placeholder?: string;
  disabled: boolean;
  required?: boolean;
  onChange: (next: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(event.target as Node)) {
        setOpen(false);
      }
    };
    document.addEventListener("mousedown", onPointerDown);
    return () => document.removeEventListener("mousedown", onPointerDown);
  }, [open]);

  return (
    <div ref={rootRef} className="model-combobox">
      <input
        value={value}
        required={required}
        disabled={disabled}
        spellCheck={false}
        placeholder={placeholder}
        onFocus={() => {
          if (options.length > 0) setOpen(true);
        }}
        onClick={() => {
          if (options.length > 0) setOpen(true);
        }}
        onKeyDown={(event) => {
          if (event.key === "Escape" && open) {
            event.stopPropagation();
            setOpen(false);
          } else if (event.key === "ArrowDown" && options.length > 0) {
            setOpen(true);
          }
        }}
        onChange={(event) => onChange(event.target.value)}
      />
      {options.length > 0 && (
        <button
          type="button"
          className="model-combobox-toggle"
          aria-label="展开模型列表"
          aria-expanded={open}
          disabled={disabled}
          tabIndex={-1}
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => setOpen((current) => !current)}
        >
          ▾
        </button>
      )}
      {open && options.length > 0 && (
        <div className="model-combobox-menu" role="listbox">
          {options.map((option) => {
            const selected = option === value.trim();
            return (
              <button
                key={option}
                type="button"
                role="option"
                aria-selected={selected}
                className={selected ? "is-selected" : undefined}
                onMouseDown={(event) => event.preventDefault()}
                onClick={() => {
                  onChange(option);
                  setOpen(false);
                }}
              >
                <span>{option}</span>
                {selected && <span className="model-combobox-check">✓</span>}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}

function ModelRouteEditor({
  target,
  providers,
  defaultModel,
  disabled,
  saving,
  error,
  onClose,
  onSave,
}: {
  target: Exclude<EditorTarget<ApiProfile>, { action: "delete" }>;
  providers: readonly PlatformAccount[];
  defaultModel: ProjectVideoModel;
  disabled: boolean;
  saving: boolean;
  error: string;
  onClose: () => void;
  onSave: (profile: ApiProfile) => void;
}) {
  const titleId = useId();
  const adding = target.action === "add";
  const [profile, setProfile] = useState<ApiProfile>(() => ({
    ...target.profile,
    modality: target.profile.modality === "audio" ? "audio" : "video",
    resolutions:
      target.profile.modality === "audio"
        ? ""
        : compactResolutionsJson(target.profile.resolutions),
    modelFamilies: [...(target.profile.modelFamilies ?? [])],
  }));

  const isAudio = profile.modality === "audio";
  const selectedProvider =
    providers.find((item) => item.id === profile.providerId) ?? providers[0];
  const platform = selectedProvider?.platform ?? profile.type ?? "autodl";
  const isAutodl = platform === "autodl";
  const isQianwen = platform === "qianwen";
  const isXiaoyunque = platform === "xiaoyunque";

  const toggleFamily = (family: ProjectVideoModel) => {
    setProfile((current) => {
      const has = current.modelFamilies.includes(family);
      const next = has
        ? current.modelFamilies.filter((item) => item !== family)
        : [...current.modelFamilies, family];
      return { ...current, modelFamilies: next };
    });
  };

  const applyModalityChange = (nextModality: RouteModality) => {
    const prov = selectedProvider;
    setProfile((current) => {
      if ((current.modality ?? "video") === nextModality) return current;
      if (nextModality === "audio") {
        return {
          ...audioApiProfile(
            current.id,
            current.name,
            platform,
            prov?.id ?? current.providerId,
            prov?.baseUrl ?? "",
          ),
          notes: current.notes ?? "",
          hasAuthorization: prov?.hasAuthorization ?? current.hasAuthorization,
        };
      }
      return {
        ...emptyApiProfile(
          current.id,
          current.name,
          platform,
          current.modelFamilies,
          prov?.id ?? current.providerId,
          prov?.baseUrl ?? "",
        ),
        modality: "video",
        notes: current.notes ?? "",
        hasAuthorization: prov?.hasAuthorization ?? current.hasAuthorization,
      };
    });
  };

  const applyProviderChange = (nextProviderId: string) => {
    const nextProvider = providers.find((item) => item.id === nextProviderId);
    if (!nextProvider) return;
    setProfile((current) => {
      if (nextProvider.platform !== current.type) {
        if (current.modality === "audio") {
          return {
            ...audioApiProfile(
              current.id,
              current.name,
              nextProvider.platform,
              nextProvider.id,
              nextProvider.baseUrl,
            ),
            notes: current.notes ?? "",
            hasAuthorization: nextProvider.hasAuthorization,
          };
        }
        return {
          ...emptyApiProfile(
            current.id,
            current.name,
            nextProvider.platform,
            current.modelFamilies,
            nextProvider.id,
            nextProvider.baseUrl,
          ),
          modality: "video",
          notes: current.notes ?? "",
          hasAuthorization: nextProvider.hasAuthorization,
        };
      }
      return {
        ...current,
        providerId: nextProvider.id,
        type: nextProvider.platform,
        hasAuthorization: nextProvider.hasAuthorization,
      };
    });
  };

  const fillVideoDefaults = () => {
    if (adding && isAutodl && !isAudio) {
      setProfile((current) => fillEmptyAutodlPreset(current));
    }
  };

  return (
    <div className="modal-backdrop api-child-backdrop" onClick={onClose}>
      <section
        className="modal api-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        onClick={(event) => event.stopPropagation()}
        onKeyDown={(event) => {
          if (event.key === "Escape") onClose();
        }}
      >
        <h2 id={titleId}>
          {adding ? ui.apiProfiles.add : ui.apiProfiles.editTitle}
        </h2>
        <form
          className="api-compact-form"
          onSubmit={(event) => {
            event.preventDefault();
            onSave({
              ...profile,
              providerId: selectedProvider?.id ?? profile.providerId,
              type: platform,
              hasAuthorization: selectedProvider?.hasAuthorization ?? false,
            });
          }}
        >
          <div className="api-form-grid-2">
            <label className="api-form-row">
              <span className="api-form-label">所属平台</span>
              <select
                value={selectedProvider?.id ?? ""}
                required
                disabled={disabled}
                onChange={(event) => applyProviderChange(event.target.value)}
              >
                <option value="" disabled>
                  {ui.apiProfiles.chooseProvider}
                </option>
                {providers.map((item) => (
                  <option key={item.id} value={item.id}>
                    {item.name}（
                    {API_PLATFORM_TYPES.find((p) => p.id === item.platform)
                      ?.label ?? item.platform}
                    ）
                  </option>
                ))}
              </select>
            </label>

            <div className="api-form-row">
              <span className="api-form-label">模型类型</span>
              <div className="mode-switch">
                <button
                  type="button"
                  aria-pressed={!isAudio}
                  disabled={disabled}
                  onClick={() => applyModalityChange("video")}
                >
                  视频
                </button>
                <button
                  type="button"
                  aria-pressed={isAudio}
                  disabled={disabled}
                  onClick={() => applyModalityChange("audio")}
                >
                  音频
                </button>
              </div>
            </div>
          </div>

          {adding && selectedProvider && isAudio && (isAutodl || isQianwen) && (
            <label className="api-form-row">
              <span className="api-form-label">快速预设</span>
              <select
                value=""
                disabled={disabled}
                onChange={(event) => {
                  const val = event.target.value;
                  if (!val) return;
                  setProfile({
                    ...audioApiProfile(
                      profile.id,
                      val,
                      platform,
                      selectedProvider.id,
                      selectedProvider.baseUrl,
                      val,
                    ),
                    notes: profile.notes ?? "",
                    hasAuthorization: selectedProvider.hasAuthorization,
                  });
                }}
              >
                <option value="">选择预设（可选）…</option>
                {isAutodl &&
                  AUTODL_AUDIO_PRESETS.map((preset) => (
                    <option key={preset.id} value={preset.workflow}>
                      {preset.label}
                    </option>
                  ))}
                {isQianwen &&
                  QIANWEN_AUDIO_OPTIONS.map((model) => (
                    <option key={model} value={model}>
                      {model}（暂不支持直接生成）
                    </option>
                  ))}
              </select>
            </label>
          )}

          {adding && selectedProvider && !isAudio && (
            <label className="api-form-row">
              <span className="api-form-label">快速预设</span>
              <select
                value=""
                disabled={disabled}
                onChange={(event) => {
                  const id = event.target.value;
                  if (platform === "autodl") {
                    const preset = AUTODL_RESOLUTION_PRESETS.find(
                      (item) => item.id === id,
                    );
                    if (preset) {
                      setProfile(
                        autodlApiProfile(
                          profile.id,
                          preset,
                          selectedProvider.id,
                          selectedProvider.baseUrl,
                        ),
                      );
                    }
                  } else if (platform === "qianwen") {
                    const preset = QIANWEN_PRESETS.find(
                      (item) => item.id === id,
                    );
                    if (preset) {
                      setProfile(
                        qianwenApiProfile(
                          profile.id,
                          preset,
                          selectedProvider.id,
                          selectedProvider.baseUrl,
                        ),
                      );
                    }
                  } else {
                    const preset = XIAOYUNQUE_PRESETS.find(
                      (item) => item.id === id,
                    );
                    if (preset) {
                      setProfile(
                        xiaoyunqueApiProfile(
                          profile.id,
                          preset,
                          selectedProvider.id,
                          selectedProvider.baseUrl,
                        ),
                      );
                    }
                  }
                }}
              >
                <option value="">选择预设（可选）…</option>
                {platform === "autodl" &&
                  AUTODL_RESOLUTION_PRESETS.map((preset) => (
                    <option key={preset.id} value={preset.id}>
                      {preset.label}
                    </option>
                  ))}
                {platform === "qianwen" &&
                  QIANWEN_PRESETS.map((preset) => (
                    <option key={preset.id} value={preset.id}>
                      {preset.label}
                    </option>
                  ))}
                {platform === "xiaoyunque" &&
                  XIAOYUNQUE_PRESETS.map((preset) => (
                    <option key={preset.id} value={preset.id}>
                      {preset.label}
                    </option>
                  ))}
              </select>
            </label>
          )}

          <div
            className={
              isQianwen || isXiaoyunque || (!isAudio && isAutodl)
                ? "api-form-grid-2"
                : undefined
            }
          >
            <label className="api-form-row">
              <span className="api-form-label">
                {ui.generation.profileName}
              </span>
              <input
                autoFocus
                value={profile.name}
                required
                disabled={disabled}
                onChange={(event) =>
                  setProfile({ ...profile, name: event.target.value })
                }
                onBlur={fillVideoDefaults}
              />
            </label>

            {(isQianwen || isXiaoyunque) && (
              <div className="api-form-row">
                <span className="api-form-label">{ui.generation.model}</span>
                <ModelNameCombobox
                  value={profile.model ?? ""}
                  required
                  disabled={disabled}
                  placeholder={
                    isAudio
                      ? isQianwen
                        ? "如 qwen-audio-3.1-tts-flash"
                        : "平台音频模型名"
                      : isXiaoyunque
                        ? "如 Seedance_2.6、Seedance_2.6_Flash"
                        : ui.generation.modelPlaceholder
                  }
                  options={
                    isAudio
                      ? isQianwen
                        ? QIANWEN_AUDIO_OPTIONS
                        : []
                      : isXiaoyunque
                        ? XIAOYUNQUE_MODEL_OPTIONS
                        : HAPPYWAN_MODEL_OPTIONS
                  }
                  onChange={(nextModel) =>
                    setProfile({ ...profile, model: nextModel })
                  }
                />
              </div>
            )}

            {!isAudio && isAutodl && (
              <label className="api-form-row">
                <span className="api-form-label">默认种子</span>
                <input
                  value={profile.defaultSeed}
                  inputMode="numeric"
                  disabled={disabled}
                  placeholder={ui.generation.defaultSeedPlaceholder}
                  onChange={(event) =>
                    setProfile({
                      ...profile,
                      defaultSeed: event.target.value.replace(/[^0-9]/g, ""),
                    })
                  }
                />
              </label>
            )}
          </div>

          {isAudio && (isQianwen || isXiaoyunque) && (
            <small className="api-form-hint">
              当前支持直接生成 AutoDL 配音模型；千问与小云雀的音频模型可先保存，暂不支持直接生成。
            </small>
          )}

          {!isAudio && (
            <div className="api-form-row">
              <span className="api-form-label">提示词风格</span>
              <div className="api-form-inline-group">
                <div className="api-editor-toggles">
                  {PROJECT_VIDEO_MODELS.map((item) => (
                    <label key={item.id} className="checkbox-label">
                      <input
                        type="checkbox"
                        checked={profile.modelFamilies.includes(item.id)}
                        disabled={disabled}
                        onChange={() => toggleFamily(item.id)}
                      />
                      {item.shortLabel}
                    </label>
                  ))}
                </div>
                <small className="muted">可选，留空表示通用</small>
              </div>
            </div>
          )}

          <label className="api-form-row">
            <span className="api-form-label">备注</span>
            <input
              value={profile.notes ?? ""}
              disabled={disabled}
              placeholder="可选，例如：适合长镜头、双人对话稳定"
              onChange={(event) =>
                setProfile({ ...profile, notes: event.target.value })
              }
            />
          </label>

          {!isAudio && isXiaoyunque ? (
            (() => {
              const matrix = extractXiaoyunqueResolutionMatrix(
                profile.resolutions,
              );
              const parsedList = tryParseResolutionsJson(profile.resolutions);
              const lowerModel = (profile.model ?? "").trim().toLowerCase();
              const has1080p = matrix.resolutions.includes("1080p");
              const knownNo1080p = [
                "seedance2.0_fast_vision",
                "seedance_2.0_mini",
                "seedance_2.0_mini_lite",
              ].includes(lowerModel);
              const toggleTier = (tier: XiaoyunqueResolutionTier) => {
                const nextTiers = matrix.resolutions.includes(tier)
                  ? matrix.resolutions.filter((item) => item !== tier)
                  : [...matrix.resolutions, tier];
                const ratios = matrix.ratios.length
                  ? matrix.ratios
                  : (["16:9"] as XiaoyunqueRatioOption[]);
                setProfile({
                  ...profile,
                  resolutions: buildXiaoyunqueResolutionsJson(
                    nextTiers,
                    ratios,
                  ),
                });
              };
              const toggleRatio = (ratio: XiaoyunqueRatioOption) => {
                const nextRatios = matrix.ratios.includes(ratio)
                  ? matrix.ratios.filter((item) => item !== ratio)
                  : [...matrix.ratios, ratio];
                const tiers = matrix.resolutions.length
                  ? matrix.resolutions
                  : (["480p", "720p"] as XiaoyunqueResolutionTier[]);
                setProfile({
                  ...profile,
                  resolutions: buildXiaoyunqueResolutionsJson(
                    tiers,
                    nextRatios,
                  ),
                });
              };
              return (
                <div className="resolution-matrix-group">
                  <div className="api-form-row">
                    <span className="api-form-label">视频分辨率</span>
                    <div className="api-editor-toggles">
                      {XIAOYUNQUE_RESOLUTION_TIERS.map((tier) => (
                        <label key={tier} className="checkbox-label">
                          <input
                            type="checkbox"
                            checked={matrix.resolutions.includes(tier)}
                            disabled={disabled}
                            onChange={() => toggleTier(tier)}
                          />
                          {tier}
                        </label>
                      ))}
                    </div>
                  </div>
                  <div className="api-form-row">
                    <span className="api-form-label">画幅比例</span>
                    <div className="api-editor-toggles">
                      {XIAOYUNQUE_RATIO_OPTIONS.map((opt) => (
                        <label key={opt.value} className="checkbox-label">
                          <input
                            type="checkbox"
                            checked={matrix.ratios.includes(opt.value)}
                            disabled={disabled}
                            onChange={() => toggleRatio(opt.value)}
                          />
                          {opt.label}
                        </label>
                      ))}
                    </div>
                  </div>
                  {parsedList.length > 0 ? (
                    <small className="api-inline-hint">
                      已选组合（{parsedList.length} 项）：
                      {parsedList.join("、")}
                    </small>
                  ) : (
                    <p className="warning-text">
                      请至少勾选 1 个分辨率和 1 个画幅比例。
                    </p>
                  )}
                  {has1080p && lowerModel !== "seedance2.0_vision" && (
                    <small className="warning-text">
                      {knownNo1080p
                        ? `小云雀 ${profile.model} 不支持 1080p，建议取消勾选 1080p。`
                        : ui.apiProfiles.xiaoyunque1080pWarning}
                    </small>
                  )}
                </div>
              );
            })()
          ) : (
            !isAudio && (
              <div className="api-form-row-block">
                <label className="api-form-row">
                  <span className="api-form-label">
                    {ui.generation.resolutions}
                  </span>
                  <input
                    className="mono-input"
                    value={profile.resolutions}
                    required
                    disabled={disabled}
                    spellCheck={false}
                    onChange={(event) =>
                      setProfile({
                        ...profile,
                        resolutions: event.target.value,
                      })
                    }
                  />
                </label>
                {isQianwen && (
                  <small className="api-form-hint">
                    {ui.generation.qianwenResolutionsHint}
                  </small>
                )}
              </div>
            )
          )}

          {!isAudio && isQianwen && (
            <div className="api-form-row">
              <span className="api-form-label">生成选项</span>
              <div className="api-editor-toggles">
                <label className="checkbox-label">
                  <input
                    type="checkbox"
                    checked={profile.audio !== false}
                    disabled={disabled}
                    onChange={(event) =>
                      setProfile({ ...profile, audio: event.target.checked })
                    }
                  />
                  {ui.generation.qianwenAudio}
                </label>
                <label className="checkbox-label">
                  <input
                    type="checkbox"
                    checked={Boolean(profile.watermark)}
                    disabled={disabled}
                    onChange={(event) =>
                      setProfile({
                        ...profile,
                        watermark: event.target.checked,
                      })
                    }
                  />
                  {ui.generation.qianwenWatermark}
                </label>
                <label className="checkbox-label">
                  <input
                    type="checkbox"
                    checked={Boolean(profile.promptExtend)}
                    disabled={disabled}
                    onChange={(event) =>
                      setProfile({
                        ...profile,
                        promptExtend: event.target.checked,
                      })
                    }
                  />
                  {ui.apiProfiles.qianwenPromptExtend}
                </label>
              </div>
            </div>
          )}

          {(!isAudio || isAutodl) && (
            <div className="api-endpoints-fields">
              <label className="api-form-row">
                <span className="api-form-label">
                  {ui.generation.submitUrl}
                </span>
                <input
                  className="mono-input"
                  value={profile.submitUrl}
                  required
                  disabled={disabled}
                  spellCheck={false}
                  placeholder={
                    isAutodl ? ui.generation.submitUrlHint : undefined
                  }
                  onChange={(event) =>
                    setProfile({
                      ...profile,
                      submitUrl: event.target.value,
                    })
                  }
                  onBlur={fillVideoDefaults}
                />
              </label>
              <label className="api-form-row">
                <span className="api-form-label">
                  {ui.generation.queryUrl}
                </span>
                <input
                  className="mono-input"
                  value={profile.queryUrl}
                  required
                  disabled={disabled}
                  spellCheck={false}
                  placeholder={
                    isAutodl ? ui.generation.queryUrlHint : undefined
                  }
                  onChange={(event) =>
                    setProfile({
                      ...profile,
                      queryUrl: event.target.value,
                    })
                  }
                />
              </label>
              {!isAudio && isXiaoyunque && (
                <label className="api-form-row">
                  <span className="api-form-label">上传地址</span>
                  <input
                    className="mono-input"
                    value={profile.uploadUrl ?? ""}
                    required
                    disabled={disabled}
                    spellCheck={false}
                    onChange={(event) =>
                      setProfile({
                        ...profile,
                        uploadUrl: event.target.value,
                      })
                    }
                  />
                </label>
              )}
            </div>
          )}

          {error && (
            <p className="warning-text" role="alert">
              {error}
            </p>
          )}
          <div className="modal-actions">
            <button type="button" disabled={saving} onClick={onClose}>
              {ui.cancel}
            </button>
            <button
              type="submit"
              className="primary-button"
              disabled={
                disabled ||
                !selectedProvider ||
                !profile.name.trim() ||
                ((!isAudio || isAutodl) &&
                  (!profile.submitUrl.trim() || !profile.queryUrl.trim())) ||
                (!isAudio && isXiaoyunque && !profile.uploadUrl?.trim()) ||
                (!isAudio && !profile.resolutions.trim()) ||
                ((isQianwen || isXiaoyunque) && !profile.model?.trim())
              }
            >
              {saving ? ui.busy : ui.save}
            </button>
          </div>
        </form>
      </section>
    </div>
  );
}

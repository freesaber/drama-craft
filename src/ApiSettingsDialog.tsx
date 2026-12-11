import { useCallback, useEffect, useId, useRef, useState } from "react";
import { api, errorMessage } from "./api";
import { ui } from "./i18n";
import type {
  ApiPlatformType,
  ApiProfile,
  AudioApiProfile,
  AudioSettings,
  GenerationSettings,
  PlatformAccount,
  ProjectVideoModel,
  SupportedVideoModel,
} from "./types";
import {
  API_PLATFORM_TYPES,
  AUTODL_RESOLUTION_PRESETS,
  HAPPYWAN_MODEL_OPTIONS,
  PLATFORM_ENDPOINT_PRESETS,
  PROJECT_VIDEO_MODELS,
  QIANWEN_PRESETS,
  XIAOYUNQUE_MODEL_OPTIONS,
  XIAOYUNQUE_PRESETS,
  activeRouteIdForModel,
  autodlApiProfile,
  compactResolutionsJson,
  emptyApiProfile,
  emptyPlatformAccount,
  fillEmptyAutodlPreset,
  migrateGenerationSettings,
  projectModelLabel,
  qianwenApiProfile,
  routeSupportsModel,
  xiaoyunqueApiProfile,
  type AutodlPreset,
  type QianwenPreset,
} from "./videoWorkflows";

type ProfileList<Profile> = { profiles: Profile[]; activeProfileId: string };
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
  projectModel = "h3",
  busy,
  onClose,
  onSaved,
}: DialogProps<GenerationSettings> & {
  projectModel?: SupportedVideoModel;
}) {
  const titleId = useId();
  const deleteTitleId = useId();
  const [settings, setSettings] = useState<GenerationSettings | null>(null);
  const [tab, setTab] = useState<"routes" | "providers">("routes");
  const [onlyCurrentModel, setOnlyCurrentModel] = useState(true);
  const [pendingDefaultId, setPendingDefaultId] = useState<string | null>(null);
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
        if (alive) setSettings(migrateGenerationSettings(raw));
      })
      .catch((reason) => {
        if (alive) setError(errorMessage(reason));
      });
    return () => {
      alive = false;
    };
  }, []);

  const currentDefaultId = settings
    ? activeRouteIdForModel(settings, projectModel)
    : "";
  const selectedDefaultId = pendingDefaultId ?? currentDefaultId;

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
        setPendingDefaultId(null);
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
    if (!selectedDefaultId || selectedDefaultId === currentDefaultId) {
      onClose();
      return;
    }
    const nextActiveIds: Record<string, string> = {
      ...(settings.activeProfileIds ?? {}),
      [projectModel]: selectedDefaultId,
    };
    const nextActiveId = settings.activeProfileId || selectedDefaultId;
    if (
      await persist({
        ...settings,
        activeProfileId: nextActiveId,
        activeProfileIds: nextActiveIds,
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
    ? onlyCurrentModel
      ? settings.profiles.filter((item) =>
          routeSupportsModel(item, projectModel),
        )
      : settings.profiles
    : [];

  const routeDeletion =
    routeTarget?.action === "delete" && settings
      ? settings.profiles.filter((item) => item.id !== routeTarget.profile.id)
      : null;

  const deletingRouteDefault =
    routeTarget?.action === "delete" &&
    routeTarget.profile.id === currentDefaultId;

  const replacementRoute = routeDeletion?.find((item) =>
    routeSupportsModel(item, projectModel),
  );

  const providerDependencyCount =
    providerTarget?.action === "delete" && settings
      ? settings.profiles.filter(
          (item) => item.providerId === providerTarget.provider.id,
        ).length
      : 0;

  const formatFamilies = (profile: ApiProfile) => {
    const list = profile.modelFamilies?.length
      ? profile.modelFamilies
      : [profile.type === "qianwen" ? "wan" : "h3"];
    return list
      .map(
        (family) =>
          PROJECT_VIDEO_MODELS.find((m) => m.id === family)?.shortLabel ??
          family,
      )
      .join(" / ");
  };

  const formatProviderCell = (profile: ApiProfile) => {
    const provider = settings?.providers.find(
      (item) => item.id === profile.providerId,
    );
    const platformName =
      API_PLATFORM_TYPES.find((item) => item.id === profile.type)?.label ??
      profile.type;
    if (!provider) return platformName;
    const tokenMark = provider.hasAuthorization ? "✓" : "未填密钥";
    return `${provider.name}（${platformName} · ${tokenMark}）`;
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
            <h2 id={titleId}>{ui.generation.apiSettings}</h2>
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
                        projectModel === "wan"
                          ? "qianwen"
                          : projectModel === "seedance"
                            ? "xiaoyunque"
                            : "autodl",
                      ),
                    });
                    return;
                  }
                  const preferredProvider =
                    settings?.providers.find((p) =>
                      projectModel === "wan"
                        ? p.platform === "qianwen"
                        : projectModel === "seedance"
                          ? p.platform === "xiaoyunque"
                          : p.platform === "autodl",
                    ) ?? settings?.providers[0];
                  if (!preferredProvider) {
                    setTab("providers");
                    setProviderTarget({
                      action: "add",
                      provider: emptyPlatformAccount(
                        crypto.randomUUID(),
                        projectModel === "wan"
                          ? "qianwen"
                          : projectModel === "seedance"
                            ? "xiaoyunque"
                            : "autodl",
                      ),
                    });
                    return;
                  }
                  setRouteTarget({
                    action: "add",
                    profile: emptyApiProfile(
                      crypto.randomUUID(),
                      "",
                      preferredProvider.platform,
                      [projectModel],
                      preferredProvider.id,
                      preferredProvider.baseUrl,
                    ),
                  });
                }}
              >
                {tab === "providers"
                  ? ui.apiProfiles.addProvider
                  : ui.apiProfiles.add}
              </button>
            </div>
          </header>

          {tab === "routes" ? (
            <>
              <p className="api-locked-notice">
                {ui.videoModelLockedHint(projectModelLabel(projectModel))}
              </p>
              <div className="api-filter-bar">
                <p className="api-list-hint">{ui.apiProfiles.defaultHint}</p>
                <label className="checkbox-label">
                  <input
                    type="checkbox"
                    checked={onlyCurrentModel}
                    onChange={(event) =>
                      setOnlyCurrentModel(event.target.checked)
                    }
                  />
                  {ui.apiProfiles.onlyCurrentModel}
                </label>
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
                        <th scope="col">{ui.apiProfiles.providerColumn}</th>
                        <th scope="col">{ui.apiProfiles.familiesColumn}</th>
                        <th scope="col">{ui.apiProfiles.modelColumn}</th>
                        <th scope="col">{ui.apiProfiles.actions}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {visibleRoutes.map((profile) => {
                        const compatible = routeSupportsModel(
                          profile,
                          projectModel,
                        );
                        return (
                          <tr key={profile.id}>
                            <td>
                              <input
                                type="radio"
                                name={titleId}
                                aria-label={ui.apiProfiles.setDefault(
                                  profile.name,
                                )}
                                checked={
                                  compatible && profile.id === selectedDefaultId
                                }
                                disabled={disabled || !compatible}
                                onChange={() => setPendingDefaultId(profile.id)}
                              />
                            </td>
                            <th scope="row">{profile.name}</th>
                            <td>{formatProviderCell(profile)}</td>
                            <td>
                              <span className="api-family-badge">
                                {formatFamilies(profile)}
                              </span>
                            </td>
                            <td>{profile.model || "工作流"}</td>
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
            </>
          ) : (
            <>
              <p className="api-list-hint">
                {ui.apiProfiles.providerBaseUrlHint}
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
          defaultModel={projectModel}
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
            const nextActiveIds = { ...(settings.activeProfileIds ?? {}) };
            for (const family of profile.modelFamilies) {
              if (!nextActiveIds[family]) nextActiveIds[family] = profile.id;
            }
            void persist({
              ...settings,
              profiles: nextProfiles,
              activeProfileId: settings.activeProfileId || profile.id,
              activeProfileIds: nextActiveIds,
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
                      const nextForFamily = routeDeletion.find((item) =>
                        routeSupportsModel(
                          item,
                          family as ProjectVideoModel,
                        ),
                      );
                      if (nextForFamily) nextActiveIds[family] = nextForFamily.id;
                      else delete nextActiveIds[family];
                    }
                  }
                  void persist({
                    ...settings,
                    profiles: routeDeletion,
                    activeProfileId:
                      settings.activeProfileId === routeTarget.profile.id
                        ? (routeDeletion[0]?.id ?? "")
                        : settings.activeProfileId,
                    activeProfileIds: nextActiveIds,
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
          onSubmit={(event) => {
            event.preventDefault();
            onSave(provider, tokenDraft);
          }}
        >
          <label>
            {ui.apiProfiles.providerPlatform}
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
          {presets.length > 1 && (
            <label>
              {ui.apiProfiles.providerPreset}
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
          )}
          <label>
            {ui.apiProfiles.providerName}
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
          <label>
            {ui.apiProfiles.providerBaseUrl}
            <input
              value={provider.baseUrl}
              required
              disabled={disabled}
              spellCheck={false}
              onChange={(event) =>
                setProvider({ ...provider, baseUrl: event.target.value })
              }
            />
            <small>{ui.apiProfiles.providerBaseUrlHint}</small>
          </label>
          <label htmlFor={tokenId}>
            {provider.platform === "qianwen"
              ? ui.generation.qianwenAuthorization
              : ui.generation.authorization}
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
          <small className="api-inline-hint">
            {provider.platform === "qianwen"
              ? ui.generation.qianwenAuthorizationHint
              : ui.generation.authorizationHint}
          </small>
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
  const modelListId = useId();
  const adding = target.action === "add";
  const [profile, setProfile] = useState<ApiProfile>(() => ({
    ...target.profile,
    resolutions: compactResolutionsJson(target.profile.resolutions),
    modelFamilies: target.profile.modelFamilies?.length
      ? [...target.profile.modelFamilies]
      : [defaultModel],
  }));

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

  const applyProviderChange = (nextProviderId: string) => {
    const nextProvider = providers.find((item) => item.id === nextProviderId);
    if (!nextProvider) return;
    setProfile((current) => {
      if (nextProvider.platform !== current.type) {
        return {
          ...emptyApiProfile(
            current.id,
            current.name,
            nextProvider.platform,
            current.modelFamilies.length
              ? current.modelFamilies
              : [defaultModel],
            nextProvider.id,
            nextProvider.baseUrl,
          ),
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
    if (adding && isAutodl) {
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
          <label>
            {ui.apiProfiles.selectProvider}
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

          {adding && selectedProvider && (
            <label>
              {ui.apiProfiles.chooseModelPreset}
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
                <option value="">{ui.apiProfiles.chooseModelPreset}</option>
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

          <label>
            {ui.generation.profileName}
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

          <div className="api-family-group">
            <span>{ui.apiProfiles.modelFamiliesLabel}</span>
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
            <small className="api-inline-hint">
              {ui.apiProfiles.modelFamiliesHint}
            </small>
          </div>

          {(isQianwen || isXiaoyunque) && (
            <label>
              {ui.generation.model}
              <input
                list={modelListId}
                value={profile.model ?? ""}
                required
                disabled={disabled}
                spellCheck={false}
                placeholder={
                  isXiaoyunque
                    ? "MiniMax-H3、wan3.0 或 Seedance_2.5"
                    : ui.generation.modelPlaceholder
                }
                onChange={(event) =>
                  setProfile({ ...profile, model: event.target.value })
                }
              />
              <datalist id={modelListId}>
                {(isXiaoyunque
                  ? XIAOYUNQUE_MODEL_OPTIONS
                  : HAPPYWAN_MODEL_OPTIONS
                ).map((model) => (
                  <option key={model} value={model} />
                ))}
              </datalist>
              <small>
                {isXiaoyunque
                  ? ui.apiProfiles.xiaoyunqueModelHint
                  : ui.generation.modelHint}
              </small>
            </label>
          )}

          <label>
            {ui.generation.submitUrl}
            <input
              value={profile.submitUrl}
              required
              disabled={disabled}
              spellCheck={false}
              onChange={(event) =>
                setProfile({ ...profile, submitUrl: event.target.value })
              }
              onBlur={fillVideoDefaults}
            />
            <small>
              {isXiaoyunque
                ? ui.apiProfiles.xiaoyunqueSubmitHint
                : isQianwen
                  ? ui.generation.qianwenSubmitHint
                  : ui.generation.submitUrlHint}
            </small>
          </label>

          <label>
            {ui.generation.queryUrl}
            <input
              value={profile.queryUrl}
              required
              disabled={disabled}
              spellCheck={false}
              onChange={(event) =>
                setProfile({ ...profile, queryUrl: event.target.value })
              }
            />
            <small>
              {isXiaoyunque
                ? ui.apiProfiles.xiaoyunqueQueryHint
                : isQianwen
                  ? ui.generation.qianwenQueryHint
                  : ui.generation.queryUrlHint}
            </small>
          </label>

          {isXiaoyunque && (
            <label>
              {ui.apiProfiles.uploadUrl}
              <input
                value={profile.uploadUrl ?? ""}
                required
                disabled={disabled}
                spellCheck={false}
                onChange={(event) =>
                  setProfile({ ...profile, uploadUrl: event.target.value })
                }
              />
              <small>{ui.apiProfiles.uploadUrlHint}</small>
            </label>
          )}

          <div className="api-editor-parameters">
            <label>
              {ui.generation.resolutions}
              <input
                value={profile.resolutions}
                required
                disabled={disabled}
                spellCheck={false}
                onChange={(event) =>
                  setProfile({ ...profile, resolutions: event.target.value })
                }
              />
              {(isQianwen || isXiaoyunque) && (
                <small>
                  {isXiaoyunque
                    ? ui.apiProfiles.xiaoyunqueResolutionsHint
                    : ui.generation.qianwenResolutionsHint}
                </small>
              )}
            </label>
            {isAutodl && (
              <label>
                {ui.generation.defaultSeed}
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

          {isQianwen && (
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
                !profile.modelFamilies.length ||
                !profile.submitUrl.trim() ||
                !profile.queryUrl.trim() ||
                (isXiaoyunque && !profile.uploadUrl?.trim()) ||
                !profile.resolutions.trim() ||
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

function emptyAudioProfile(id: string, name: string): AudioApiProfile {
  return {
    id,
    name,
    type: "autodl",
    submitUrl:
      "https://autodl.art/api/v1/comfyui/comfyui_workflow/indextts2-v1",
    queryUrl:
      "https://autodl.art/api/v1/comfyui/comfyui_workflow/result/{task_id}",
    hasAuthorization: false,
  };
}

export function AudioApiDialog(props: DialogProps<AudioSettings>) {
  return (
    <ApiSettingsDialog<AudioApiProfile, AudioSettings>
      {...props}
      title={ui.audio.apiSettings}
      submitHint={ui.audio.submitHint}
      load={api.audioSettings}
      save={api.setAudioSettings}
      readToken={api.audioAuthorization}
      create={emptyAudioProfile}
    />
  );
}

function ApiSettingsDialog<
  Profile extends {
    id: string;
    name: string;
    type: string;
    submitUrl: string;
    queryUrl: string;
    hasAuthorization: boolean;
  },
  Settings extends ProfileList<Profile>,
>({
  busy,
  onClose,
  onSaved,
  title,
  lockedNotice,
  lockedPlatform,
  submitHint,
  load,
  save,
  readToken,
  create,
  createAutodlPreset,
  createQianwenPreset,
}: DialogProps<Settings> & {
  title: string;
  lockedNotice?: string;
  lockedPlatform?: ApiPlatformType;
  submitHint: string;
  load: () => Promise<Settings>;
  save: (
    settings: Settings,
    tokens: Record<string, string>,
  ) => Promise<Settings>;
  readToken: (id: string) => Promise<string>;
  create: (id: string, name: string) => Profile;
  createAutodlPreset?: (id: string, preset: AutodlPreset) => Profile;
  createQianwenPreset?: (id: string, preset: QianwenPreset) => Profile;
}) {
  const titleId = useId();
  const deleteTitleId = useId();
  const [settings, setSettings] = useState<Settings | null>(null);
  const [pendingDefaultId, setPendingDefaultId] = useState<string | null>(null);
  const [target, setTarget] = useState<EditorTarget<Profile> | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [checkingBalanceId, setCheckingBalanceId] = useState<string | null>(
    null,
  );
  const [balances, setBalances] = useState<Record<string, string>>({});
  const addButton = useRef<HTMLButtonElement>(null);
  const opener = useRef<HTMLElement | null>(null);
  const disabled = busy || saving;
  const selectedDefaultId = pendingDefaultId ?? settings?.activeProfileId ?? "";

  useEffect(() => {
    let alive = true;
    void load()
      .then((value) => {
        if (alive) setSettings(value);
      })
      .catch((reason) => {
        if (alive) setError(errorMessage(reason));
      });
    return () => {
      alive = false;
    };
  }, [load]);

  const loaded = settings !== null;
  useEffect(() => {
    if (target || !loaded) return;
    const button = opener.current;
    if (button?.isConnected) button.focus();
    else addButton.current?.focus();
    opener.current = null;
  }, [target, loaded]);

  const open = (next: EditorTarget<Profile>, button: HTMLElement) => {
    opener.current = button;
    setError("");
    setTarget(next);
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
    setTarget(null);
    setError("");
  };

  const persist = async (
    next: Settings,
    tokens: Record<string, string> = {},
  ) => {
    if (disabled) return false;
    setSaving(true);
    setError("");
    try {
      const saved = await save(next, tokens);
      setSettings(saved);
      setPendingDefaultId((id) =>
        id !== saved.activeProfileId &&
        saved.profiles.some((item) => item.id === id)
          ? id
          : null,
      );
      setTarget(null);
      onSaved(saved);
      return true;
    } catch (reason) {
      setError(errorMessage(reason));
      return false;
    } finally {
      setSaving(false);
    }
  };

  const confirmDefault = async () => {
    if (!settings || disabled) return;
    if (
      selectedDefaultId === settings.activeProfileId ||
      (await persist({ ...settings, activeProfileId: selectedDefaultId }))
    ) {
      onClose();
    }
  };

  const deletion =
    target?.action === "delete" && settings
      ? settings.profiles.filter((profile) => profile.id !== target.profile.id)
      : null;
  const deletingDefault =
    target?.action === "delete" &&
    target.profile.id === settings?.activeProfileId;

  const formatTypeCell = (profile: Profile) => {
    const base =
      API_PLATFORM_TYPES.find((item) => item.id === profile.type)?.label ??
      profile.type;
    if (isVideoProfile(profile) && profile.type === "qianwen" && profile.model) {
      return `${base} · ${profile.model}`;
    }
    return base;
  };

  return (
    <>
      <div
        className="modal-backdrop"
        onClick={() => {
          if (!saving && !target) onClose();
        }}
      >
        <section
          className="modal api-list-modal"
          role="dialog"
          aria-modal={!target}
          aria-labelledby={titleId}
          inert={target !== null}
          onClick={(event) => event.stopPropagation()}
          onKeyDown={(event) => {
            if (event.key === "Escape" && !saving) onClose();
          }}
        >
          <header className="api-list-header">
            <h2 id={titleId}>{title}</h2>
            <button
              ref={addButton}
              type="button"
              className="primary-button"
              disabled={disabled || !settings}
              onClick={(event) =>
                open(
                  { action: "add", profile: create(crypto.randomUUID(), "") },
                  event.currentTarget,
                )
              }
            >
              {ui.apiProfiles.add}
            </button>
          </header>
          {lockedNotice && (
            <p className="api-locked-notice">{lockedNotice}</p>
          )}
          <p className="api-list-hint">{ui.apiProfiles.defaultHint}</p>
          {settings?.profiles.length ? (
            <div className="api-list-table">
              <table>
                <thead>
                  <tr>
                    <th scope="col">{ui.apiProfiles.defaultColumn}</th>
                    <th scope="col">{ui.generation.profileName}</th>
                    <th scope="col">{ui.generation.platformType}</th>
                    <th scope="col">{ui.apiProfiles.tokenColumn}</th>
                    <th scope="col">{ui.apiProfiles.actions}</th>
                  </tr>
                </thead>
                <tbody>
                  {settings.profiles.map((profile) => (
                    <tr key={profile.id}>
                      <td>
                        <input
                          type="radio"
                          name={titleId}
                          aria-label={ui.apiProfiles.setDefault(profile.name)}
                          checked={profile.id === selectedDefaultId}
                          disabled={disabled}
                          onChange={() => setPendingDefaultId(profile.id)}
                        />
                      </td>
                      <th scope="row">{profile.name}</th>
                      <td>{formatTypeCell(profile)}</td>
                      <td
                        className={
                          profile.hasAuthorization ? "token-saved" : "muted"
                        }
                      >
                        {profile.hasAuthorization
                          ? ui.apiProfiles.tokenSaved
                          : ui.apiProfiles.tokenMissing}
                      </td>
                      <td>
                        <div className="api-profile-actions">
                          <button
                            type="button"
                            disabled={disabled}
                            onClick={(event) =>
                              open(
                                { action: "edit", profile },
                                event.currentTarget,
                              )
                            }
                          >
                            {ui.apiProfiles.edit}
                          </button>
                          <button
                            type="button"
                            className="danger-button"
                            disabled={disabled}
                            onClick={(event) =>
                              open(
                                { action: "delete", profile },
                                event.currentTarget,
                              )
                            }
                          >
                            {ui.apiProfiles.delete}
                          </button>
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : (
            <p className="muted">
              {settings ? ui.generation.noProfiles : !error && ui.busy}
            </p>
          )}
          {!target && error && (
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
      {settings && target && target.action !== "delete" && (
        <ApiProfileEditor
          target={target}
          disabled={disabled}
          saving={saving}
          error={error}
          lockedPlatform={lockedPlatform}
          submitHint={submitHint}
          readToken={readToken}
          createAutodlPreset={createAutodlPreset}
          createQianwenPreset={createQianwenPreset}
          onClose={closeChild}
          onSave={(profile, token) =>
            void persist(
              {
                ...settings,
                profiles:
                  target.action === "add"
                    ? [...settings.profiles, profile]
                    : settings.profiles.map((item) =>
                        item.id === profile.id ? profile : item,
                      ),
                activeProfileId: settings.activeProfileId || profile.id,
              },
              token === undefined ? {} : { [profile.id]: token },
            )
          }
        />
      )}
      {settings && target?.action === "delete" && deletion && (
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
            <p>{ui.apiProfiles.deleteHint(target.profile.name)}</p>
            {deletingDefault && deletion[0] && (
              <p>{ui.apiProfiles.replacementHint(deletion[0].name)}</p>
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
                onClick={() =>
                  void persist({
                    ...settings,
                    profiles: deletion,
                    activeProfileId: deletingDefault
                      ? (deletion[0]?.id ?? "")
                      : settings.activeProfileId,
                  })
                }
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

function isVideoProfile(profile: { type: string }): profile is ApiProfile {
  return "resolutions" in profile;
}

function ApiProfileEditor<
  Profile extends {
    id: string;
    name: string;
    type: string;
    submitUrl: string;
    queryUrl: string;
    hasAuthorization: boolean;
  },
>({
  target,
  disabled,
  saving,
  error,
  lockedPlatform,
  submitHint,
  readToken,
  createAutodlPreset,
  createQianwenPreset,
  onClose,
  onSave,
}: {
  target: EditorTarget<Profile>;
  disabled: boolean;
  saving: boolean;
  error: string;
  lockedPlatform?: ApiPlatformType;
  submitHint: string;
  readToken: (id: string) => Promise<string>;
  createAutodlPreset?: (id: string, preset: AutodlPreset) => Profile;
  createQianwenPreset?: (id: string, preset: QianwenPreset) => Profile;
  onClose: () => void;
  onSave: (profile: Profile, token: string | undefined) => void;
}) {
  const titleId = useId();
  const tokenId = useId();
  const modelListId = useId();
  const [profile, setProfile] = useState<Profile>(() =>
    isVideoProfile(target.profile)
      ? ({
          ...target.profile,
          resolutions: compactResolutionsJson(target.profile.resolutions),
        } as unknown as Profile)
      : target.profile,
  );
  const [tokenDraft, setTokenDraft] = useState<string>();
  const [loadedToken, setLoadedToken] = useState<string>();
  const [showToken, setShowToken] = useState(false);
  const [readingToken, setReadingToken] = useState(false);
  const [tokenError, setTokenError] = useState("");
  const token = tokenDraft ?? loadedToken;
  const tokenLocked = profile.hasAuthorization && token === undefined;
  const video = isVideoProfile(profile) ? profile : null;
  const isQianwen = video !== null && (lockedPlatform === "qianwen" || video.type === "qianwen");
  const adding = target.action === "add";

  const toggleToken = async () => {
    if (showToken) {
      setShowToken(false);
      return;
    }
    if (tokenLocked) {
      setReadingToken(true);
      setTokenError("");
      try {
        setLoadedToken(await readToken(profile.id));
      } catch (reason) {
        setTokenError(errorMessage(reason));
        return;
      } finally {
        setReadingToken(false);
      }
    }
    setShowToken(true);
  };

  const fillVideoDefaults = () => {
    if (adding && video && !isQianwen) {
      setProfile({
        ...profile,
        ...fillEmptyAutodlPreset(video),
      } as unknown as Profile);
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
          onSubmit={(event) => {
            event.preventDefault();
            onSave(profile, tokenDraft);
          }}
        >
          {adding && createAutodlPreset && (
            <label>
              {ui.generation.addPreset}
              <select
                value=""
                disabled={disabled}
                onChange={(event) => {
                  const preset = AUTODL_RESOLUTION_PRESETS.find(
                    (item) => item.id === event.target.value,
                  );
                  if (preset) setProfile(createAutodlPreset(profile.id, preset));
                }}
              >
                <option value="">{ui.generation.choosePreset}</option>
                {AUTODL_RESOLUTION_PRESETS.map((preset) => (
                  <option key={preset.id} value={preset.id}>
                    {preset.label}
                  </option>
                ))}
              </select>
            </label>
          )}
          {adding && createQianwenPreset && (
            <label>
              {ui.generation.addQianwenPreset}
              <select
                value=""
                disabled={disabled}
                onChange={(event) => {
                  const preset = QIANWEN_PRESETS.find(
                    (item) => item.id === event.target.value,
                  );
                  if (preset)
                    setProfile(createQianwenPreset(profile.id, preset));
                }}
              >
                <option value="">{ui.generation.chooseQianwenPreset}</option>
                {QIANWEN_PRESETS.map((preset) => (
                  <option key={preset.id} value={preset.id}>
                    {preset.label}
                  </option>
                ))}
              </select>
            </label>
          )}
          <label>
            {ui.generation.profileName}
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
          {isQianwen && video && (
            <label>
              {ui.generation.model}
              <input
                list={modelListId}
                value={video.model ?? ""}
                required
                disabled={disabled}
                spellCheck={false}
                placeholder={ui.generation.modelPlaceholder}
                onChange={(event) =>
                  setProfile({
                    ...profile,
                    model: event.target.value,
                  } as unknown as Profile)
                }
              />
              <datalist id={modelListId}>
                {HAPPYWAN_MODEL_OPTIONS.map((model) => (
                  <option key={model} value={model} />
                ))}
              </datalist>
              <small>{ui.generation.modelHint}</small>
            </label>
          )}
          <label>
            {ui.generation.submitUrl}
            <input
              value={profile.submitUrl}
              required
              disabled={disabled}
              spellCheck={false}
              placeholder={
                isQianwen
                  ? ui.generation.qianwenSubmitUrlPlaceholder
                  : ui.generation.submitUrlPlaceholder
              }
              onChange={(event) =>
                setProfile({ ...profile, submitUrl: event.target.value })
              }
              onBlur={fillVideoDefaults}
            />
            <small>{submitHint}</small>
          </label>
          <label>
            {ui.generation.queryUrl}
            <input
              value={profile.queryUrl}
              required
              disabled={disabled}
              spellCheck={false}
              placeholder={
                isQianwen
                  ? ui.generation.qianwenQueryUrlPlaceholder
                  : ui.generation.queryUrlPlaceholder
              }
              onChange={(event) =>
                setProfile({ ...profile, queryUrl: event.target.value })
              }
            />
            <small>
              {isQianwen
                ? ui.generation.qianwenQueryHint
                : ui.generation.queryUrlHint}
            </small>
          </label>
          {video && (
            <>
              <div className="api-editor-parameters">
                <label>
                  {ui.generation.resolutions}
                  <input
                    value={video.resolutions}
                    required
                    disabled={disabled}
                    spellCheck={false}
                    placeholder={
                      isQianwen
                        ? ui.generation.qianwenResolutionsPlaceholder
                        : ui.generation.resolutionsPlaceholder
                    }
                    onChange={(event) =>
                      setProfile({
                        ...profile,
                        resolutions: event.target.value,
                      } as unknown as Profile)
                    }
                  />
                  {isQianwen && (
                    <small>{ui.generation.qianwenResolutionsHint}</small>
                  )}
                </label>
                {!isQianwen && (
                  <label>
                    {ui.generation.defaultSeed}
                    <input
                      value={video.defaultSeed}
                      inputMode="numeric"
                      disabled={disabled}
                      placeholder={ui.generation.defaultSeedPlaceholder}
                      onChange={(event) =>
                        setProfile({
                          ...profile,
                          defaultSeed: event.target.value.replace(
                            /[^0-9]/g,
                            "",
                          ),
                        } as unknown as Profile)
                      }
                    />
                  </label>
                )}
              </div>
              {isQianwen && (
                <div className="api-editor-toggles">
                  <label className="checkbox-label">
                    <input
                      type="checkbox"
                      checked={video.audio !== false}
                      disabled={disabled}
                      onChange={(event) =>
                        setProfile({
                          ...profile,
                          audio: event.target.checked,
                        } as unknown as Profile)
                      }
                    />
                    {ui.generation.qianwenAudio}
                  </label>
                  <label className="checkbox-label">
                    <input
                      type="checkbox"
                      checked={Boolean(video.watermark)}
                      disabled={disabled}
                      onChange={(event) =>
                        setProfile({
                          ...profile,
                          watermark: event.target.checked,
                        } as unknown as Profile)
                      }
                    />
                    {ui.generation.qianwenWatermark}
                  </label>
                </div>
              )}
            </>
          )}
          <label htmlFor={tokenId}>
            {isQianwen
              ? ui.generation.qianwenAuthorization
              : ui.generation.authorization}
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
                isQianwen
                  ? ui.generation.qianwenAuthorizationPlaceholder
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
          <small className="api-inline-hint">
            {isQianwen
              ? ui.generation.qianwenAuthorizationHint
              : ui.generation.authorizationHint}
          </small>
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
                !profile.name.trim() ||
                !profile.submitUrl.trim() ||
                !profile.queryUrl.trim() ||
                (video !== null && !video.resolutions.trim()) ||
                (isQianwen && !video?.model?.trim())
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

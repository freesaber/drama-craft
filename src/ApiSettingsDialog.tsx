import { useCallback, useEffect, useId, useRef, useState } from "react";
import { api, errorMessage } from "./api";
import { ui } from "./i18n";
import type {
  ApiPlatformType,
  ApiProfile,
  AudioApiProfile,
  AudioSettings,
  GenerationSettings,
  SupportedVideoModel,
} from "./types";
import {
  API_PLATFORM_TYPES,
  AUTODL_RESOLUTION_PRESETS,
  HAPPYWAN_MODEL_OPTIONS,
  QIANWEN_PRESETS,
  activeProfileIdForPlatform,
  autodlApiProfile,
  compactResolutionsJson,
  emptyApiProfile,
  fillEmptyAutodlPreset,
  migrateGenerationSettings,
  platformForProjectModel,
  profilesForPlatform,
  projectModelLabel,
  qianwenApiProfile,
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

export function VideoApiDialog({
  projectModel = "h3",
  ...props
}: DialogProps<GenerationSettings> & {
  projectModel?: SupportedVideoModel;
}) {
  const lockedPlatform = platformForProjectModel(projectModel);
  const fullSettingsRef = useRef<GenerationSettings | null>(null);

  const load = useCallback(async (): Promise<GenerationSettings> => {
    const full = migrateGenerationSettings(await api.generationSettings());
    fullSettingsRef.current = full;
    return {
      ...full,
      profiles: profilesForPlatform(full, lockedPlatform),
      activeProfileId: activeProfileIdForPlatform(full, lockedPlatform),
    };
  }, [lockedPlatform]);

  const save = useCallback(
    async (
      scoped: GenerationSettings,
      tokens: Record<string, string>,
    ): Promise<GenerationSettings> => {
      const base = fullSettingsRef.current ?? {
        profiles: [],
        activeProfileId: "",
        activeProfileIds: {},
        defaultResolution: scoped.defaultResolution,
      };
      const otherProfiles = base.profiles.filter(
        (profile) => (profile.type || "autodl") !== lockedPlatform,
      );
      const mergedProfiles = [...otherProfiles, ...scoped.profiles];
      const nextActiveIds: Record<string, string> = {
        ...(base.activeProfileIds ?? {}),
      };
      if (scoped.activeProfileId) {
        nextActiveIds[lockedPlatform] = scoped.activeProfileId;
      } else {
        delete nextActiveIds[lockedPlatform];
      }
      const nextActiveProfileId =
        scoped.activeProfileId ||
        (mergedProfiles.some((item) => item.id === base.activeProfileId)
          ? base.activeProfileId
          : (mergedProfiles[0]?.id ?? ""));
      const saved = migrateGenerationSettings(
        await api.setGenerationSettings(
          {
            ...scoped,
            profiles: mergedProfiles,
            activeProfileId: nextActiveProfileId,
            activeProfileIds: nextActiveIds,
          },
          tokens,
        ),
      );
      fullSettingsRef.current = saved;
      return {
        ...saved,
        profiles: profilesForPlatform(saved, lockedPlatform),
        activeProfileId: activeProfileIdForPlatform(saved, lockedPlatform),
      };
    },
    [lockedPlatform],
  );

  const handleSaved = useCallback(
    (_scoped: GenerationSettings) => {
      if (fullSettingsRef.current) props.onSaved(fullSettingsRef.current);
    },
    [props],
  );

  const create = useCallback(
    (id: string, name: string) => emptyApiProfile(id, name, lockedPlatform),
    [lockedPlatform],
  );

  return (
    <ApiSettingsDialog<ApiProfile, GenerationSettings>
      busy={props.busy}
      onClose={props.onClose}
      onSaved={handleSaved}
      title={ui.generation.apiSettings}
      lockedNotice={ui.videoModelLockedHint(projectModelLabel(projectModel))}
      lockedPlatform={lockedPlatform}
      submitHint={
        lockedPlatform === "qianwen"
          ? ui.generation.qianwenSubmitHint
          : ui.generation.submitUrlHint
      }
      load={load}
      save={save}
      readToken={api.generationAuthorization}
      create={create}
      createAutodlPreset={
        lockedPlatform === "autodl" ? autodlApiProfile : undefined
      }
      createQianwenPreset={
        lockedPlatform === "qianwen" ? qianwenApiProfile : undefined
      }
    />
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

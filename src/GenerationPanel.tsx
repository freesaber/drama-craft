import { useEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { api, errorMessage } from "./api";
import { withMediaRevision } from "./mediaUrl";
import {
  generationPromptIssues,
  inferWanTaskMode,
  isValidDurationForOptions,
  mediaKind,
  prepareGenerationSelection,
  regenerationSelections,
  shotAudioInputs,
  shotImageInputs,
  sourceReferenceTag,
  type InputAsset,
} from "./generationInputs";
import { Asset } from "./Preview";
import {
  canRetryGenerationDownload,
  retryGenerationDownload,
} from "./generationRetry";
import VideoPromptEditor from "./VideoPromptEditor";
import VideoPlayerModal from "./VideoPlayerModal";
import VideoTrimModal from "./VideoTrimModal";
import { ui } from "./i18n";
import {
  alignResolutionOption,
  isRouteReady,
  isXiaoyunqueSeedance20,
  normalizeProjectVideoModel,
  optionsFromProfile,
  profileForVideoBinding,
  routeDisplayName,
  videoApiName,
  type VideoApiOptions,
} from "./videoWorkflows";
import type {
  ApiProfile,
  BoardField,
  EpisodeData,
  GenerationRecord,
  PlatformAccount,
  Project,
  ShotCard,
  WanTaskMode,
} from "./types";

function Thumbnail({
  project,
  document,
  item,
  refreshKey,
  onOpen,
}: {
  project: Project;
  document: string;
  item: InputAsset;
  refreshKey: number;
  onOpen: () => void;
}) {
  const [src, setSrc] = useState("");
  const kind = mediaKind(item.reference);
  useEffect(() => {
    let alive = true;
    setSrc("");
    void api
      .media(project.handle, document, item.reference)
      .then((media) => {
        if (alive && media.path)
          setSrc(
            withMediaRevision(
              convertFileSrc(media.path),
              `${refreshKey}:${media.revision ?? ""}`,
            ),
          );
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [project.handle, document, item.reference, refreshKey]);
  return (
    <button
      type="button"
      className="generation-thumb"
      title={`${item.label}：${item.reference}`}
      onClick={onOpen}
    >
      {src && kind === "image" ? (
        <img key={src} src={src} alt="" />
      ) : (
        <span>{kind === "audio" ? "♫" : "▧"}</span>
      )}
      <small>{item.label}</small>
    </button>
  );
}

const running = (status: string) =>
  ![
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

interface GenerationReviewRequest {
  document: string;
  shotId: string;
  profileId: string;
  duration: number;
  resolution: string;
  seedOverride?: string;
  taskMode?: WanTaskMode;
  regeneration: boolean;
}

export default function GenerationPanel({
  card,
  episode,
  project,
  document,
  refreshKey,
  busy,
  defaultVideoApiProfileId,
  videoProviders = [],
  videoApiProfiles,
  videoWorkflow,
  configure,
  useVideo,
  renderField,
  savePrompt,
  promptReadonly,
  video,
  onMediaChanged,
}: {
  card: ShotCard;
  episode: EpisodeData;
  project: Project;
  document: string;
  refreshKey: number;
  busy: boolean;
  defaultVideoApiProfileId: string;
  videoProviders?: readonly PlatformAccount[];
  videoApiProfiles: readonly ApiProfile[];
  videoWorkflow: VideoApiOptions;
  configure: () => void;
  useVideo: (reference: string) => Promise<void>;
  renderField: (key: BoardField, multiline?: boolean) => React.ReactNode;
  savePrompt: (value: string) => Promise<void>;
  promptReadonly: boolean;
  video: React.ReactNode;
  onMediaChanged?: (message: string) => void;
}) {
  const [seedOverride, setSeedOverride] = useState<string>();
  const [history, setHistory] = useState<GenerationRecord[]>([]);
  const [task, setTask] = useState<GenerationRecord | null>(null);
  const [error, setError] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [retryingTaskId, setRetryingTaskId] = useState<string | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<GenerationRecord | null>(
    null,
  );
  const [deleting, setDeleting] = useState(false);
  const [preview, setPreview] = useState<InputAsset | null>(null);
  const [playingVideo, setPlayingVideo] = useState<GenerationRecord | null>(
    null,
  );
  const [trimmingVideo, setTrimmingVideo] = useState<string | null>(null);
  const [reviewOpen, setReviewOpen] = useState(false);
  const [reviewBasePrompt, setReviewBasePrompt] = useState("");
  const [reviewPrompt, setReviewPrompt] = useState("");
  const [reviewImageInputs, setReviewImageInputs] = useState<InputAsset[]>([]);
  const [reviewAudioInputs, setReviewAudioInputs] = useState<InputAsset[]>([]);
  const [reviewImages, setReviewImages] = useState<boolean[]>([]);
  const [reviewAudios, setReviewAudios] = useState<boolean[]>([]);
  const [reviewRequest, setReviewRequest] =
    useState<GenerationReviewRequest | null>(null);
  const applied = useRef(new Set<string>());
  const useVideoRef = useRef(useVideo);
  useVideoRef.current = useVideo;

  useEffect(() => {
    setSeedOverride(undefined);
  }, [videoWorkflow.defaultSeed]);

  useEffect(() => {
    setReviewOpen(false);
    setDeleteTarget(null);
  }, [card.id, document]);

  const promptDialect = normalizeProjectVideoModel(project.metadata.videoModel);
  const isAtTagModel = promptDialect !== "h3";
  const platformType = videoWorkflow.platformType;
  const hasVideoInputs = card.videoInputs.length > 0;

  const imageInputs = useMemo(
    () =>
      shotImageInputs(
        card,
        episode,
        hasVideoInputs ? Infinity : videoWorkflow.maxImages,
        promptDialect,
      ),
    [card, episode, hasVideoInputs, videoWorkflow.maxImages, promptDialect],
  );
  const audioInputs = useMemo(
    () =>
      shotAudioInputs(
        card,
        episode,
        hasVideoInputs ? Infinity : videoWorkflow.maxAudios,
        promptDialect,
      ),
    [card, episode, hasVideoInputs, videoWorkflow.maxAudios, promptDialect],
  );
  const reviewApiChoices = useMemo(
    () =>
      videoApiProfiles.map((profile) => {
        const provider = videoProviders.find(
          (item) => item.id === profile.providerId,
        );
        const options = optionsFromProfile(profile, promptDialect);
        const ready = isRouteReady(profile);
        return {
          profile,
          provider,
          displayName: routeDisplayName(profile, provider),
          options,
          ready,
        };
      }),
    [videoApiProfiles, videoProviders, promptDialect],
  );
  const maxRouteImages = useMemo(
    () =>
      Math.max(
        videoWorkflow.maxImages,
        ...reviewApiChoices.map((choice) => choice.options.maxImages),
      ),
    [videoWorkflow.maxImages, reviewApiChoices],
  );
  const maxRouteAudios = useMemo(
    () =>
      Math.max(
        videoWorkflow.maxAudios,
        ...reviewApiChoices.map((choice) => choice.options.maxAudios),
      ),
    [videoWorkflow.maxAudios, reviewApiChoices],
  );
  const reviewAllImageInputs = useMemo(
    () =>
      hasVideoInputs
        ? imageInputs
        : shotImageInputs(card, episode, maxRouteImages, promptDialect),
    [card, episode, hasVideoInputs, imageInputs, maxRouteImages, promptDialect],
  );
  const reviewAllAudioInputs = useMemo(
    () =>
      hasVideoInputs
        ? audioInputs
        : shotAudioInputs(card, episode, maxRouteAudios, promptDialect),
    [card, episode, hasVideoInputs, audioInputs, maxRouteAudios, promptDialect],
  );
  const reviewApi = reviewApiChoices.find(
    ({ profile, ready }) => ready && profile.id === reviewRequest?.profileId,
  );
  const reviewOptions = reviewApi?.options ?? videoWorkflow;
  const reviewResolutions = reviewApi?.options.resolutions ?? [];
  const reviewResolution =
    alignResolutionOption(reviewRequest?.resolution ?? "", reviewResolutions) ??
    "";
  const reviewSeed =
    reviewRequest?.seedOverride ?? reviewApi?.options.defaultSeed ?? "";
  const selectedImageCount = reviewImages.filter(Boolean).length;
  const selectedAudioCount = reviewAudios.filter(Boolean).length;
  const canUseFirstFrameMode =
    reviewOptions.supportsFirstFrameMode &&
    selectedImageCount >= 1 &&
    selectedImageCount <= 2 &&
    selectedAudioCount === 0;
  const xiaoyunque1080pMismatch =
    reviewOptions.platformType === "xiaoyunque" &&
    reviewResolution.toLowerCase().startsWith("1080p") &&
    reviewOptions.model.toLowerCase() !== "seedance2.0_vision";
  const exceedsMaxImages = selectedImageCount > reviewOptions.maxImages;
  const exceedsMaxAudios = selectedAudioCount > reviewOptions.maxAudios;
  const seedance20AudioOnly =
    isXiaoyunqueSeedance20(reviewOptions) &&
    selectedImageCount === 0 &&
    selectedAudioCount > 0;
  const durationOutOfRange = reviewRequest
    ? !isValidDurationForOptions(reviewRequest.duration, reviewOptions)
    : false;
  const effectiveWanTaskMode: WanTaskMode =
    canUseFirstFrameMode && reviewRequest?.taskMode === "first_frame"
      ? "first_frame"
      : "reference";
  const reviewIssues = useMemo(
    () =>
      generationPromptIssues(
        reviewPrompt,
        selectedImageCount,
        selectedAudioCount,
        promptDialect,
      ),
    [reviewPrompt, selectedImageCount, selectedAudioCount, promptDialect],
  );
  const loadHistory = async () => {
    const records = await api.generationHistory(
      project.handle,
      document,
      card.id,
    );
    setHistory(records);
    const active = records.find((record) => running(record.status));
    if (active) setTask(active);
  };
  useEffect(() => {
    void loadHistory().catch((e) => setError(errorMessage(e)));
  }, [project.handle, document, card.id]);

  useEffect(() => {
    if (!task || !running(task.status)) return;
    let cancelled = false;
    const timer = window.setTimeout(() => {
      void api
        .pollGeneration(project.handle, task.taskId)
        .then(async (next) => {
          if (cancelled) return;
          setTask(next);
          setHistory((items) => [
            next,
            ...items.filter((item) => item.taskId !== next.taskId),
          ]);
          setError(next.error ?? "");
          if (next.localFile && !applied.current.has(next.taskId)) {
            applied.current.add(next.taskId);
            await useVideoRef.current(next.localFile);
          }
        })
        .catch((e) => {
          if (!cancelled) {
            setError(errorMessage(e));
            setTask((current) => (current ? { ...current } : current));
          }
        });
    }, platformType !== "autodl" ? 5000 : 3000);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [task, project.handle, platformType]);

  const openReview = (
    prompt: string,
    reviewImageAssets: InputAsset[],
    reviewAudioAssets: InputAsset[],
    request: Omit<GenerationReviewRequest, "profileId">,
    images = reviewImageAssets.map(() => true),
    audios = reviewAudioAssets.map(() => true),
    preservePrompt = false,
  ) => {
    if (!reviewApiChoices.some(({ ready }) => ready)) {
      configure();
      return;
    }
    const defaultApi = reviewApiChoices.find(
      ({ profile, ready }) => ready && profile.id === defaultVideoApiProfileId,
    );
    const prepared = prepareGenerationSelection(
      prompt,
      reviewImageAssets,
      reviewAudioAssets,
      images,
      audios,
      promptDialect,
    );
    const chosenImages = images.filter(Boolean).length;
    const chosenAudios = audios.filter(Boolean).length;
    const initialRoute =
      defaultApi ?? reviewApiChoices.find(({ ready }) => ready);
    setReviewBasePrompt(prompt);
    setReviewImageInputs(reviewImageAssets);
    setReviewAudioInputs(reviewAudioAssets);
    setReviewImages(images);
    setReviewAudios(audios);
    setReviewPrompt(preservePrompt ? prompt : prepared.prompt);
    setReviewRequest({
      ...request,
      profileId: initialRoute?.profile.id ?? "",
      taskMode:
        request.taskMode ?? inferWanTaskMode(card, chosenImages, chosenAudios),
    });
    setError("");
    setReviewOpen(true);
  };

  const openSubmissionReview = () => {
    openReview(
      card.fields.videoPrompt.value,
      reviewAllImageInputs,
      reviewAllAudioInputs,
      {
        document,
        shotId: card.id,
        duration: Number(card.fields.duration.value || "5"),
        resolution:
          card.fields.resolution.value.trim() ||
          videoWorkflow.defaultResolution,
        seedOverride,
        regeneration: false,
      },
    );
  };

  const openRegenerationReview = (record: GenerationRecord) => {
    const selected = regenerationSelections(
      reviewAllImageInputs,
      reviewAllAudioInputs,
      record,
      promptDialect,
    );
    openReview(
      record.prompt,
      reviewAllImageInputs,
      reviewAllAudioInputs,
      {
        document: record.document,
        shotId: record.shotId,
        duration: record.duration,
        resolution: record.resolution,
        seedOverride: record.seed === null ? "" : String(record.seed),
        regeneration: true,
      },
      selected.images,
      selected.audios,
      true,
    );
  };

  const rebuildReviewPrompt = (images: boolean[], audios: boolean[]) => {
    setReviewPrompt(
      prepareGenerationSelection(
        reviewBasePrompt,
        reviewImageInputs,
        reviewAudioInputs,
        images,
        audios,
        promptDialect,
      ).prompt,
    );
  };

  const setReviewImage = (index: number, selected: boolean) => {
    if (!isAtTagModel && reviewOptions.requiresImage && index === 0) return;
    const next = reviewImages.map((value, current) =>
      current === index ? selected : value,
    );
    setReviewImages(next);
    rebuildReviewPrompt(next, reviewAudios);
  };

  const setReviewAudio = (index: number, selected: boolean) => {
    const next = reviewAudios.map((value, current) =>
      current === index ? selected : value,
    );
    setReviewAudios(next);
    rebuildReviewPrompt(reviewImages, next);
  };

  const submit = async () => {
    if (!reviewRequest || !reviewApi || !reviewResolution) return;
    setSubmitting(true);
    setError("");
    try {
      const { duration } = reviewRequest;
      const submittedSeed =
        reviewOptions.supportsSeed && reviewSeed ? Number(reviewSeed) : null;
      if (!isValidDurationForOptions(duration, reviewOptions))
        throw new Error(
          reviewOptions.minDuration === 1 &&
            reviewOptions.maxDuration === 15 &&
            !reviewOptions.supportsAutoDuration
            ? ui.generation.invalidDuration
            : ui.generation.invalidRangeDuration(
                reviewOptions.minDuration,
                reviewOptions.maxDuration,
                reviewOptions.supportsAutoDuration,
              ),
        );
      if (submittedSeed !== null && !Number.isSafeInteger(submittedSeed))
        throw new Error(ui.generation.invalidSeed);
      const next = await api.submitGeneration(
        project.handle,
        reviewApi.profile.id,
        {
          document: reviewRequest.document,
          shotId: reviewRequest.shotId,
          prompt: reviewPrompt,
          duration,
          resolution: reviewResolution,
          seed: submittedSeed,
          imageRefs: reviewImageInputs
            .filter((_, index) => reviewImages[index] !== false)
            .map((item) => item.reference),
          audioRefs: reviewAudioInputs
            .filter((_, index) => reviewAudios[index] !== false)
            .map((item) => item.reference),
          taskMode: reviewOptions.supportsFirstFrameMode
            ? effectiveWanTaskMode
            : undefined,
        },
      );
      setReviewOpen(false);
      setTask(next);
      setHistory((items) => [
        next,
        ...items.filter((item) => item.taskId !== next.taskId),
      ]);
      if (next.localFile) {
        applied.current.add(next.taskId);
        await useVideo(next.localFile);
      }
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setSubmitting(false);
    }
  };

  const retryDownload = async (record: GenerationRecord) => {
    setRetryingTaskId(record.taskId);
    setError("");
    try {
      const next = await retryGenerationDownload(record.taskId, (taskId) =>
        api.pollGeneration(project.handle, taskId),
      );
      setTask(next);
      setHistory((items) => [
        next,
        ...items.filter((item) => item.taskId !== next.taskId),
      ]);
      applied.current.add(next.taskId);
      await useVideo(next.localFile);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setRetryingTaskId(null);
    }
  };

  const deleteVersion = async () => {
    if (!deleteTarget || deleting) return;
    setDeleting(true);
    setError("");
    try {
      await api.deleteGeneration(
        project.handle,
        document,
        card.id,
        deleteTarget.taskId,
      );
      setHistory((items) =>
        items.filter((item) => item.taskId !== deleteTarget.taskId),
      );
      setTask((current) =>
        current?.taskId === deleteTarget.taskId ? null : current,
      );
      applied.current.delete(deleteTarget.taskId);
      setDeleteTarget(null);
      onMediaChanged?.(ui.generation.versionDeleted);
    } catch (e) {
      setError(errorMessage(e));
      // A filesystem cleanup error can occur after the record was removed.
      await loadHistory().catch(() => undefined);
    } finally {
      setDeleting(false);
    }
  };

  return (
    <section className="shot-main generation-panel">
      <div className="shot-narrative">
        <div className="generation-fields">
          <VideoPromptEditor
            key={`${project.handle}:${document}:${card.id}`}
            value={card.fields.videoPrompt.value}
            disabled={
              busy ||
              promptReadonly ||
              Boolean(card.fields.videoPrompt.ambiguous)
            }
            save={savePrompt}
          />
          <div className="generation-parameters">
            {renderField("duration")}
            {renderField("resolution")}
            {videoWorkflow.supportsSeed && (
              <label className="board-field">
                <span>{ui.generation.seed}</span>
                <input
                  inputMode="numeric"
                  value={seedOverride ?? videoWorkflow.defaultSeed}
                  placeholder={ui.generation.randomSeed}
                  onChange={(event) =>
                    setSeedOverride(event.target.value.replace(/[^0-9]/g, ""))
                  }
                />
              </label>
            )}
          </div>
        </div>
      </div>
      <div className="generation-media">
        {trimmingVideo ? (
          <div className="shot-media">
            <div className="video-placeholder">{ui.generation.trimming}</div>
          </div>
        ) : (
          video
        )}
        <div className="generation-assets">
          <div className="generation-section-title">
            <span>{ui.generation.referenceImages}</span>
            <small>
              {ui.generation.assetCount(
                imageInputs.length,
                videoWorkflow.maxImages,
              )}
            </small>
          </div>
          <div className="generation-thumbs">
            {imageInputs.map((item, index) => (
              <div
                className="generation-thumb-wrap"
                key={`${index}-${item.reference}`}
              >
                <Thumbnail
                  project={project}
                  document={document}
                  item={{
                    ...item,
                    label: isAtTagModel ? `@图${index + 1}` : `图 ${index + 1}`,
                  }}
                  refreshKey={refreshKey}
                  onOpen={() => setPreview(item)}
                />
              </div>
            ))}
            {!imageInputs.length && <p className="muted">{ui.board.noFrame}</p>}
          </div>
          {!!audioInputs.length && (
            <>
              <div className="generation-section-title audio-title">
                <span>{ui.generation.referenceAudios}</span>
                <small>
                  {ui.generation.assetCount(
                    audioInputs.length,
                    videoWorkflow.maxAudios,
                  )}
                </small>
              </div>
              <div className="generation-thumbs">
                {audioInputs.map((item, index) => (
                  <div
                    className="generation-thumb-wrap"
                    key={`${index}-${item.reference}`}
                  >
                    <Thumbnail
                      project={project}
                      document={document}
                      item={
                        isAtTagModel
                          ? { ...item, label: `@音频${index + 1}` }
                          : item
                      }
                      refreshKey={refreshKey}
                      onOpen={() => setPreview(item)}
                    />
                  </div>
                ))}
              </div>
            </>
          )}
        </div>
      </div>
      <div className="generation-actions">
        <div className="generation-submit">
          <div className="generation-submit-status">
            <strong>
              {task && running(task.status)
                ? ui.generation.generating
                : ui.board.generate}
            </strong>
            <small>
              {task ? ui.generation.status(task.status) : ui.generation.ready}
            </small>
          </div>
          {task && (
            <div className="generation-submit-meta">
              <small>
                <span>{ui.generation.taskId}：</span>
                <span title={task.taskId}>{task.taskId}</span>
              </small>
              <small>
                <span>{ui.generation.createdAt}：</span>
                <span>{new Date(task.createdAt).toLocaleString("zh-CN")}</span>
              </small>
            </div>
          )}
          <button
            type="button"
            className="primary-button"
            disabled={
              busy ||
              submitting ||
              !!(task && running(task.status)) ||
              !card.fields.videoPrompt.value.trim() ||
              (videoWorkflow.requiresImage && !imageInputs.length)
            }
            onClick={openSubmissionReview}
          >
            {submitting ? ui.generation.submitting : ui.board.generate}
          </button>
        </div>
        {error && (
          <p className="generation-error" role="alert">
            {error}
          </p>
        )}
        {!!history.length && (
          <details className="generation-history">
            <summary>
              {ui.generation.history} <span>{history.length}</span>
            </summary>
            <div>
              {history.map((record) => (
                <article
                  key={record.taskId}
                  className={
                    record.localFile === card.fields.videoFile.value
                      ? "current"
                      : ""
                  }
                >
                  <div>
                    <strong>
                      {new Date(record.createdAt).toLocaleString("zh-CN")}
                    </strong>
                    <small>
                      {ui.generation.durationLabel(record.duration)} ·{" "}
                      {record.resolution} ·{" "}
                      {ui.generation.status(record.status)}
                    </small>
                    {record.error && (
                      <small className="generation-error">{record.error}</small>
                    )}
                  </div>
                  <div className="generation-history-actions">
                    {canRetryGenerationDownload(record) && (
                      <button
                        type="button"
                        disabled={
                          busy ||
                          submitting ||
                          retryingTaskId !== null ||
                          !!(task && running(task.status))
                        }
                        onClick={() => void retryDownload(record)}
                      >
                        {retryingTaskId === record.taskId
                          ? ui.generation.retryingDownload
                          : ui.generation.retryDownload}
                      </button>
                    )}
                    {record.localFile && (
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => setPlayingVideo(record)}
                      >
                        {ui.generation.play}
                      </button>
                    )}
                    <button
                      type="button"
                      disabled={
                        busy ||
                        submitting ||
                        !!(task && running(task.status)) ||
                        !record.prompt.trim()
                      }
                      onClick={() => openRegenerationReview(record)}
                    >
                      {ui.generation.regeneration}
                    </button>
                    {record.localFile && (
                      <>
                        <button
                          type="button"
                          disabled={busy}
                          onClick={() => {
                            setPlayingVideo(null);
                            setTrimmingVideo(record.localFile!);
                          }}
                        >
                          {ui.generation.edit}
                        </button>
                        <button
                          type="button"
                          disabled={
                            busy ||
                            record.localFile === card.fields.videoFile.value
                          }
                          onClick={() => void useVideo(record.localFile!)}
                        >
                          {record.localFile === card.fields.videoFile.value
                            ? ui.generation.inUse
                            : ui.generation.useVersion}
                        </button>
                      </>
                    )}
                    <button
                      type="button"
                      className="danger-button"
                      disabled={
                        busy ||
                        submitting ||
                        deleting ||
                        retryingTaskId !== null ||
                        !!trimmingVideo ||
                        !!playingVideo ||
                        running(record.status) ||
                        !!(
                          record.localFile &&
                          record.localFile === card.fields.videoFile.value
                        )
                      }
                      title={
                        record.localFile &&
                        record.localFile === card.fields.videoFile.value
                          ? ui.generation.deleteCurrentHint
                          : ui.generation.deleteVersionTitle
                      }
                      onClick={() => {
                        setError("");
                        setDeleteTarget(record);
                      }}
                    >
                      {ui.generation.deleteVersion}
                    </button>
                  </div>
                  <small className="generation-history-meta">
                    <span>
                      {ui.generation.submitApi}：
                      {(() => {
                        const matched = profileForVideoBinding(
                          videoApiProfiles,
                          record.provider,
                        );
                        const provider = matched
                          ? videoProviders.find(
                              (item) => item.id === matched.providerId,
                            )
                          : undefined;
                        return (
                          videoApiName(
                            record.provider?.submitUrl,
                            matched,
                            provider,
                          ) || ui.generation.unknownApi
                        );
                      })()}
                    </span>
                    <span>
                      {ui.generation.taskId}：{record.taskId}
                    </span>
                  </small>
                </article>
              ))}
            </div>
          </details>
        )}
      </div>
      {trimmingVideo && (
        <VideoTrimModal
          project={project}
          document={document}
          reference={trimmingVideo}
          refreshKey={refreshKey}
          onClose={() => setTrimmingVideo(null)}
          onSaved={() => {
            setTrimmingVideo(null);
            onMediaChanged?.(ui.generation.videoTrimmed);
          }}
        />
      )}
      {deleteTarget && (
        <div
          className="modal-backdrop"
          onMouseDown={() => {
            if (!deleting) setDeleteTarget(null);
          }}
        >
          <section
            className="modal"
            role="alertdialog"
            aria-modal="true"
            aria-labelledby={`generation-delete-${card.id}`}
            aria-describedby={`generation-delete-hint-${card.id}`}
            onMouseDown={(event) => event.stopPropagation()}
          >
            <h2 id={`generation-delete-${card.id}`}>
              {ui.generation.deleteVersionTitle}
            </h2>
            <p id={`generation-delete-hint-${card.id}`}>
              {ui.generation.deleteVersionHint}
            </p>
            <p>{new Date(deleteTarget.createdAt).toLocaleString("zh-CN")}</p>
            {deleteTarget.localFile && <p>{deleteTarget.localFile}</p>}
            {error && (
              <p className="generation-error" role="alert">
                {error}
              </p>
            )}
            <div className="modal-actions">
              <button
                type="button"
                autoFocus
                disabled={deleting}
                onClick={() => setDeleteTarget(null)}
              >
                {ui.cancel}
              </button>
              <button
                type="button"
                className="danger-button"
                disabled={
                  deleting ||
                  busy ||
                  submitting ||
                  retryingTaskId !== null ||
                  !!(
                    deleteTarget.localFile &&
                    deleteTarget.localFile === card.fields.videoFile.value
                  )
                }
                onClick={() => void deleteVersion()}
              >
                {deleting
                  ? ui.generation.deletingVersion
                  : ui.generation.confirmDeleteVersion}
              </button>
            </div>
          </section>
        </div>
      )}
      {playingVideo && (
        <VideoPlayerModal
          project={project}
          document={document}
          reference={playingVideo.localFile!}
          title={playingVideo.localFile!.replace(/.*[/\\]/, "")}
          refreshKey={refreshKey}
          generation={playingVideo}
          onClose={() => setPlayingVideo(null)}
        />
      )}
      {reviewOpen && reviewRequest && (
        <div
          className="modal-backdrop generation-submit-backdrop"
          onMouseDown={() => {
            if (!submitting) setReviewOpen(false);
          }}
        >
          <section
            className="modal generation-submit-modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby={`generation-submit-${card.id}`}
            onMouseDown={(event) => event.stopPropagation()}
          >
            <button
              type="button"
              className="modal-close"
              aria-label={ui.cancel}
              disabled={submitting}
              onClick={() => setReviewOpen(false)}
            >
              ×
            </button>
            <h2 id={`generation-submit-${card.id}`}>
              {reviewRequest.regeneration
                ? ui.generation.regenerationReviewTitle
                : ui.generation.reviewTitle}
            </h2>
            <p className="generation-review-hint">
              {reviewRequest.regeneration
                ? isAtTagModel
                  ? ui.generation.wanRegenerationReviewHint
                  : ui.generation.regenerationReviewHint
                : isAtTagModel
                  ? ui.generation.wanReviewHint
                  : ui.generation.reviewHint}
            </p>
            <div className="generation-review-parameters">
              <label className="generation-review-api">
                <span>{ui.generation.reviewApi}</span>
                <select
                  value={reviewApi?.profile.id ?? ""}
                  disabled={submitting}
                  onChange={(event) => {
                    const profileId = event.target.value;
                    setReviewRequest((current) =>
                      current ? { ...current, profileId } : current,
                    );
                    setError("");
                  }}
                >
                  <option value="" disabled>
                    {ui.generation.chooseReviewApi}
                  </option>
                  {reviewApiChoices.map(({ profile, displayName, ready }) => (
                    <option
                      key={profile.id}
                      value={profile.id}
                      disabled={!ready}
                    >
                      {ready
                        ? displayName
                        : ui.generation.unavailableReviewApi(displayName)}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                <span>{ui.board.duration}</span>
                <select
                  value={String(reviewRequest.duration)}
                  disabled={submitting}
                  onChange={(event) =>
                    setReviewRequest((current) =>
                      current
                        ? { ...current, duration: Number(event.target.value) }
                        : current,
                    )
                  }
                >
                  {durationOutOfRange && (
                    <option value={String(reviewRequest.duration)} disabled>
                      {ui.generation.chooseReviewDuration}
                    </option>
                  )}
                  {reviewOptions.supportsAutoDuration && (
                    <option value="-1">{ui.generation.autoDuration}</option>
                  )}
                  {Array.from(
                    {
                      length:
                        reviewOptions.maxDuration -
                        reviewOptions.minDuration +
                        1,
                    },
                    (_, index) => index + reviewOptions.minDuration,
                  ).map((value) => (
                    <option key={value} value={value}>
                      {value}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                <span>{ui.board.resolution}</span>
                <select
                  value={reviewResolution}
                  disabled={submitting || !reviewApi}
                  onChange={(event) => {
                    const resolution = event.target.value;
                    setReviewRequest((current) =>
                      current ? { ...current, resolution } : current,
                    );
                  }}
                >
                  <option value="" disabled>
                    {ui.generation.chooseReviewResolution}
                  </option>
                  {reviewResolutions.map((resolution) => (
                    <option key={resolution} value={resolution}>
                      {resolution}
                    </option>
                  ))}
                </select>
              </label>
              {reviewOptions.supportsSeed && (
                <label>
                  <span>{ui.generation.seed}</span>
                  <input
                    inputMode="numeric"
                    value={reviewSeed}
                    placeholder={ui.generation.randomSeed}
                    disabled={submitting}
                    onChange={(event) => {
                      const value = event.target.value.replace(/[^0-9]/g, "");
                      setReviewRequest((current) =>
                        current ? { ...current, seedOverride: value } : current,
                      );
                    }}
                  />
                </label>
              )}
              {reviewOptions.supportsFirstFrameMode && selectedImageCount > 0 && (
                <label title={ui.generation.wanFirstFrameHint}>
                  <span>{ui.generation.wanTaskMode}</span>
                  <select
                    value={effectiveWanTaskMode}
                    disabled={submitting || !canUseFirstFrameMode}
                    onChange={(event) =>
                      setReviewRequest((current) =>
                        current
                          ? {
                              ...current,
                              taskMode: event.target.value as WanTaskMode,
                            }
                          : current,
                      )
                    }
                  >
                    <option value="reference">
                      {ui.generation.wanModeReference}
                    </option>
                    <option
                      value="first_frame"
                      disabled={!canUseFirstFrameMode}
                    >
                      {ui.generation.wanModeFirstFrame}
                    </option>
                  </select>
                </label>
              )}
            </div>
            <p className="generation-review-limits">
              {ui.generation.routeLimitsSummary(
                reviewOptions.minDuration,
                reviewOptions.maxDuration,
                reviewOptions.supportsAutoDuration,
                effectiveWanTaskMode === "first_frame"
                  ? 2
                  : reviewOptions.maxImages,
                effectiveWanTaskMode === "first_frame"
                  ? 0
                  : reviewOptions.maxAudios,
              )}
            </p>
            <div className="generation-review-layout">
              <div className="generation-review-assets">
                <div className="generation-review-heading">
                  <strong>{ui.generation.referenceImages}</strong>
                  <span>
                    {selectedImageCount}/{reviewImageInputs.length}
                  </span>
                </div>
                <div className="generation-review-list">
                  {reviewImageInputs.map((item, index) => {
                    const selected = reviewImages[index] !== false;
                    const nextSlot = reviewImages
                      .slice(0, index + 1)
                      .filter(Boolean).length;
                    const sourceTag = sourceReferenceTag(
                      item,
                      "Picture",
                      index,
                      promptDialect,
                    );
                    return (
                      <div
                        className={`generation-review-asset${selected ? " selected" : ""}`}
                        key={`review-image-${index}-${item.reference}`}
                      >
                        <input
                          type="checkbox"
                          aria-label={`${ui.generation.referenceImages} ${index + 1}`}
                          checked={selected}
                          disabled={
                            (!isAtTagModel &&
                              reviewOptions.requiresImage &&
                              index === 0) ||
                            submitting
                          }
                          onChange={(event) =>
                            setReviewImage(index, event.target.checked)
                          }
                        />
                        <Thumbnail
                          project={project}
                          document={document}
                          item={{
                            ...item,
                            label: isAtTagModel ? sourceTag : `图 ${index + 1}`,
                          }}
                          refreshKey={refreshKey}
                          onOpen={() => setPreview(item)}
                        />
                        <div>
                          <strong>
                            {item.reference.replace(/.*[/\\]/, "")}
                          </strong>
                          <small>
                            {!isAtTagModel &&
                            reviewOptions.requiresImage &&
                            index === 0
                              ? ui.generation.firstFrameLocked
                              : selected
                                ? isAtTagModel
                                  ? ui.generation.renumberedTag(
                                      sourceTag,
                                      `@图${nextSlot}`,
                                    )
                                  : ui.generation.renumberedPicture(
                                      index + 1,
                                      nextSlot,
                                    )
                                : isAtTagModel
                                  ? `${sourceTag} · ${ui.generation.notSubmitted}`
                                  : ui.generation.notSubmitted}
                          </small>
                        </div>
                      </div>
                    );
                  })}
                </div>
                {!!reviewAudioInputs.length && (
                  <>
                    <div className="generation-review-heading audio-title">
                      <strong>{ui.generation.referenceAudios}</strong>
                      <span>
                        {selectedAudioCount}/{reviewAudioInputs.length}
                      </span>
                    </div>
                    <div className="generation-review-list">
                      {reviewAudioInputs.map((item, index) => {
                        const selected = reviewAudios[index] !== false;
                        const nextSlot = reviewAudios
                          .slice(0, index + 1)
                          .filter(Boolean).length;
                        const sourceTag = sourceReferenceTag(
                          item,
                          "Audio",
                          index,
                          promptDialect,
                        );
                        return (
                          <div
                            className={`generation-review-asset${selected ? " selected" : ""}`}
                            key={`review-audio-${index}-${item.reference}`}
                          >
                            <input
                              type="checkbox"
                              aria-label={`${ui.generation.referenceAudios} ${index + 1}`}
                              checked={selected}
                              disabled={submitting}
                              onChange={(event) =>
                                setReviewAudio(index, event.target.checked)
                              }
                            />
                            <Thumbnail
                              project={project}
                              document={document}
                              item={{
                                ...item,
                                label: isAtTagModel
                                  ? sourceTag
                                  : `音 ${index + 1}`,
                              }}
                              refreshKey={refreshKey}
                              onOpen={() => setPreview(item)}
                            />
                            <div>
                              <strong>
                                {item.reference.replace(/.*[/\\]/, "")}
                              </strong>
                              <small>
                                {selected
                                  ? isAtTagModel
                                    ? ui.generation.renumberedTag(
                                        sourceTag,
                                        `@音频${nextSlot}`,
                                      )
                                    : ui.generation.renumberedAudio(
                                        index + 1,
                                        nextSlot,
                                      )
                                  : isAtTagModel
                                    ? `${sourceTag} · ${ui.generation.notSubmitted}`
                                    : ui.generation.notSubmitted}
                              </small>
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  </>
                )}
              </div>
              <div className="generation-review-prompt">
                <label htmlFor={`generation-review-prompt-${card.id}`}>
                  {ui.generation.submittedPrompt}
                </label>
                <textarea
                  id={`generation-review-prompt-${card.id}`}
                  value={reviewPrompt}
                  disabled={submitting}
                  spellCheck={false}
                  onChange={(event) => setReviewPrompt(event.target.value)}
                />
                {(!!reviewIssues.length ||
                  xiaoyunque1080pMismatch ||
                  exceedsMaxImages ||
                  exceedsMaxAudios ||
                  seedance20AudioOnly ||
                  durationOutOfRange) && (
                  <div className="generation-review-warnings" role="alert">
                    {xiaoyunque1080pMismatch && (
                      <p>{ui.apiProfiles.xiaoyunque1080pWarning}</p>
                    )}
                    {exceedsMaxImages && (
                      <p>
                        {ui.generation.exceedsMaxImages(
                          selectedImageCount,
                          reviewOptions.maxImages,
                        )}
                      </p>
                    )}
                    {exceedsMaxAudios && (
                      <p>
                        {ui.generation.exceedsMaxAudios(
                          selectedAudioCount,
                          reviewOptions.maxAudios,
                        )}
                      </p>
                    )}
                    {seedance20AudioOnly && (
                      <p>{ui.generation.seedance20AudioOnlyWarning}</p>
                    )}
                    {durationOutOfRange && (
                      <p>
                        {ui.generation.durationOutOfRange(
                          reviewOptions.minDuration,
                          reviewOptions.maxDuration,
                          reviewOptions.supportsAutoDuration,
                        )}
                      </p>
                    )}
                    {reviewIssues.map((issue) => (
                      <p key={`${issue.kind}-${issue.tag}`}>
                        {issue.kind === "cancelled-reference"
                          ? ui.generation.cancelledReference(issue.tag)
                          : ui.generation.missingReference(issue.tag)}
                      </p>
                    ))}
                  </div>
                )}
              </div>
            </div>
            {error && (
              <p className="generation-error" role="alert">
                {error}
              </p>
            )}
            <div className="modal-actions">
              <button
                type="button"
                disabled={submitting}
                onClick={() => setReviewOpen(false)}
              >
                {ui.cancel}
              </button>
              <button
                type="button"
                className="primary-button"
                disabled={
                  submitting ||
                  !reviewApi ||
                  !reviewResolution ||
                  !reviewPrompt.trim() ||
                  (reviewOptions.requiresImage && selectedImageCount < 1) ||
                  exceedsMaxImages ||
                  exceedsMaxAudios ||
                  seedance20AudioOnly ||
                  xiaoyunque1080pMismatch ||
                  durationOutOfRange ||
                  reviewIssues.length > 0
                }
                onClick={() => void submit()}
              >
                {submitting
                  ? ui.generation.submitting
                  : ui.generation.confirmSubmit}
              </button>
            </div>
          </section>
        </div>
      )}
      {preview && (
        <div
          className="modal-backdrop generation-preview"
          onMouseDown={() => setPreview(null)}
        >
          <section
            className="modal"
            onMouseDown={(event) => event.stopPropagation()}
          >
            <h2>
              {preview.label} · {preview.reference}
            </h2>
            <Asset
              project={project}
              document={document}
              reference={preview.reference}
              refreshKey={refreshKey}
              hero
              compact
            />
            <div className="modal-actions">
              <button type="button" onClick={() => setPreview(null)}>
                {ui.confirm}
              </button>
            </div>
          </section>
        </div>
      )}
    </section>
  );
}

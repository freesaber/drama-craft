import { api } from "./api";
import {
  generationPromptIssues,
  inferWanTaskMode,
  isValidDurationForOptions,
  prepareGenerationSelection,
  shotAudioInputs,
  shotImageInputs,
} from "./generationInputs";
import { ui } from "./i18n";
import type {
  BatchJobItemInput,
  GenerationSettings,
  ProjectVideoModel,
  Storyboard,
} from "./types";
import {
  activeRouteIdForModel,
  alignResolutionOption,
  inferDefaultFamiliesForProfile,
  isXiaoyunqueSeedance20,
  optionsFromProfile,
  profileForVideoBinding,
  providerForRoute,
  resolutionLabelKey,
  routesForModel,
  videoApiName,
} from "./videoWorkflows";

export type BatchGenerationCandidate = Omit<BatchJobItemInput, "resolution"> & {
  missing: string[];
  hasVideo: boolean;
  apiName: string;
  previousResolution: string;
  resolutions: string[];
};

export function batchItemResolution(
  item: Pick<BatchGenerationCandidate, "previousResolution" | "resolutions">,
  override = "",
): string {
  return (
    alignResolutionOption(
      override || item.previousResolution,
      item.resolutions,
    ) ?? ""
  );
}

export function batchResolutionOptions(
  items: readonly BatchGenerationCandidate[],
): string[] {
  const first = items[0];
  if (!first) return [];
  const labels = first.resolutions.map(resolutionLabelKey);
  return [...new Set(labels)].filter((label) =>
    items.every((item) => alignResolutionOption(label, item.resolutions)),
  );
}

export async function batchGenerationCandidates(
  handle: string,
  document: string,
  board: Storyboard,
  settings: GenerationSettings,
  projectModel?: ProjectVideoModel,
  selectedRouteId?: string,
): Promise<BatchGenerationCandidate[]> {
  const fallbackActive = settings.profiles.find(
    (p) => p.id === settings.activeProfileId,
  );
  const modelFamily: ProjectVideoModel =
    projectModel ??
    fallbackActive?.modelFamilies?.[0] ??
    (fallbackActive
      ? inferDefaultFamiliesForProfile(
          fallbackActive.type || "autodl",
          fallbackActive.model,
        )[0]
      : "h3");
  const scopedProfiles = routesForModel(settings, modelFamily);
  const activeId =
    selectedRouteId && scopedProfiles.some((p) => p.id === selectedRouteId)
      ? selectedRouteId
      : projectModel
        ? activeRouteIdForModel(settings, modelFamily)
        : settings.activeProfileId;
  const active = scopedProfiles.find((profile) => profile.id === activeId);
  const media = async (reference: string) => {
    if (!reference) return null;
    try {
      const entry = await api.media(handle, document, reference);
      return entry.exists ? entry : null;
    } catch {
      return null;
    }
  };
  return Promise.all(
    board.cards.map(async (card) => {
      const currentRef = card.fields.videoFile.value.trim();
      const [current, history] = await Promise.all([
        media(currentRef),
        api.generationVideoSources(handle, document, card.id),
      ]);
      const sources = current
        ? history.filter((record) => record.localFile === currentRef)
        : [];
      let hasVideo = Boolean(current);
      if (!hasVideo || !sources.length) {
        for (const record of history) {
          const file = await media(record.localFile);
          if (!file) continue;
          hasVideo = true;
          if (!current) break;
          if (current.path && file.path === current.path) sources.push(record);
        }
      }
      const source = sources[0];
      const binding = source?.provider;
      const missing: string[] = [];
      const submitUrl = hasVideo
        ? (binding?.submitUrl ?? "")
        : (active?.submitUrl ?? "");
      let profile = active;
      if (hasVideo) {
        profile = profileForVideoBinding(scopedProfiles, binding);
        if (!current) missing.push(ui.batch.selectCurrentVideo);
        else if (
          !submitUrl ||
          sources.some((record) => record.provider?.submitUrl !== submitUrl)
        ) {
          missing.push(ui.batch.unknownVideoApi);
        } else if (!profile) missing.push(ui.batch.restoreVideoApi);
      } else if (!submitUrl) missing.push(ui.batch.configureVideoApi);
      const workflow = optionsFromProfile(profile, modelFamily);
      if (profile && !workflow.resolutions.length)
        missing.push(ui.batch.configureVideoResolution);
      const images = shotImageInputs(
        card,
        board.episode,
        modelFamily !== "h3" && card.videoInputs.length
          ? Infinity
          : workflow.maxImages,
        modelFamily,
      );
      const audios = shotAudioInputs(
        card,
        board.episode,
        modelFamily !== "h3" && card.videoInputs.length
          ? Infinity
          : workflow.maxAudios,
        modelFamily,
      );
      const sourcePrompt = card.fields.videoPrompt.value.trim();
      const { prompt, imageRefs, audioRefs } =
        modelFamily === "h3"
          ? {
              prompt: sourcePrompt,
              imageRefs: images.map((item) => item.reference),
              audioRefs: audios.map((item) => item.reference),
            }
          : prepareGenerationSelection(
              sourcePrompt,
              images,
              audios,
              [],
              [],
              modelFamily,
            );
      if (!prompt) missing.push(ui.batch.missingPrompt);
      if (workflow.requiresImage && !imageRefs.length)
        missing.push(ui.batch.missingImages);
      if (imageRefs.length > workflow.maxImages)
        missing.push(
          ui.generation.exceedsMaxImages(imageRefs.length, workflow.maxImages),
        );
      if (audioRefs.length > workflow.maxAudios)
        missing.push(
          ui.generation.exceedsMaxAudios(audioRefs.length, workflow.maxAudios),
        );
      if (
        isXiaoyunqueSeedance20(workflow) &&
        !imageRefs.length &&
        audioRefs.length
      )
        missing.push(ui.generation.seedance20AudioOnlyWarning);
      const duration = Number(card.fields.duration.value || "5");
      if (!isValidDurationForOptions(duration, workflow))
        missing.push(
          workflow.minDuration === 1 &&
            workflow.maxDuration === 15 &&
            !workflow.supportsAutoDuration
            ? ui.batch.invalidDuration
            : ui.generation.invalidRangeDuration(
                workflow.minDuration,
                workflow.maxDuration,
                workflow.supportsAutoDuration,
              ),
        );
      for (const reference of [...imageRefs, ...audioRefs]) {
        if (!(await media(reference))) missing.push(reference);
      }
      for (const issue of generationPromptIssues(
        prompt,
        imageRefs.length,
        audioRefs.length,
        modelFamily,
      )) {
        missing.push(`${ui.batch.missingPromptReference} ${issue.tag}`);
      }
      const provider = providerForRoute(settings, profile);
      return {
        shotId: card.id,
        shotTitle: card.title,
        prompt,
        duration,
        seed:
          workflow.supportsSeed && workflow.defaultSeed
            ? Number(workflow.defaultSeed)
            : null,
        imageRefs,
        audioRefs,
        taskMode: workflow.supportsFirstFrameMode
          ? inferWanTaskMode(card, imageRefs.length, audioRefs.length)
          : undefined,
        missing: [...new Set(missing)],
        hasVideo,
        sourceTaskId: source?.taskId,
        apiName: videoApiName(submitUrl, profile, provider),
        previousResolution: source?.resolution ?? "",
        resolutions: workflow.resolutions,
      };
    }),
  );
}

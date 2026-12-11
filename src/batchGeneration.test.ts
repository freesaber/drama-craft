import { afterEach, describe, expect, it, vi } from "vitest";
import { api } from "./api";
import {
  batchGenerationCandidates,
  batchItemResolution,
  batchResolutionOptions,
} from "./batchGeneration";
import { documentTemplate } from "./markdown";
import { parseStoryboard } from "./storyboard";
import {
  AUTODL_RESOLUTION_PRESETS,
  QIANWEN_PRESETS,
  XIAOYUNQUE_PRESETS,
  autodlApiProfile,
  qianwenApiProfile,
  xiaoyunqueApiProfile,
} from "./videoWorkflows";
import { ui } from "./i18n";

const active = {
  ...autodlApiProfile("active", AUTODL_RESOLUTION_PRESETS[0]),
  name: "当前生成配置",
};
const historical = {
  ...autodlApiProfile("historical", AUTODL_RESOLUTION_PRESETS[1]),
  name: "旧版生成配置",
};
const settings = {
  schemaVersion: 2,
  providers: [],
  profiles: [active, historical],
  activeProfileId: active.id,
  defaultResolution: "480p横",
};

const fixture = () =>
  parseStoryboard(documentTemplate("episode", "01 测试.md"));

afterEach(() => vi.restoreAllMocks());

describe("batch generation candidates", () => {
  it("uses all explicit Seedance mappings and validates them against the selected route", async () => {
    const board = fixture();
    const shot = board.cards[0];
    shot.fields.videoPrompt.value = "以 @图片1 为首帧，沿用 @图片12 的道具。";
    shot.fields.duration.value = "8";
    shot.videoInputs = Array.from({ length: 10 }, (_, index) => ({
      param: `reference_image_${index + 1}`,
      tag: `@图片${index === 9 ? 12 : index + 1}`,
      reference: `image-${index + 1}.png`,
      kind: "image",
    }));
    const mini = xiaoyunqueApiProfile(
      "mini",
      XIAOYUNQUE_PRESETS.find(
        (preset) => preset.model === "Seedance_2.0_mini",
      )!,
    );
    const v25 = xiaoyunqueApiProfile(
      "v25",
      XIAOYUNQUE_PRESETS.find((preset) => preset.model === "Seedance_2.5")!,
    );
    const configuration = { ...settings, profiles: [mini, v25] };
    vi.spyOn(api, "generationVideoSources").mockResolvedValue([]);
    vi.spyOn(api, "media").mockImplementation(
      async (_handle, _document, ref) =>
        ({ exists: ref.endsWith(".png") }) as Awaited<
          ReturnType<typeof api.media>
        >,
    );
    const [smaller] = await batchGenerationCandidates(
      "fixture",
      "01 测试.md",
      board,
      configuration,
      "seedance",
      mini.id,
    );
    const [larger] = await batchGenerationCandidates(
      "fixture",
      "01 测试.md",
      board,
      configuration,
      "seedance",
      v25.id,
    );
    expect(smaller.missing).toEqual([ui.generation.exceedsMaxImages(10, 9)]);
    expect(larger.missing).toEqual([]);
    expect(larger.imageRefs.at(-1)).toBe("image-10.png");
    expect(larger.prompt).toBe("以 @图1 为首帧，沿用 @图10 的道具。");
    expect(shot.fields.videoPrompt.value).toContain("@图片12");
  });

  it("keeps every shot, including missing frames and existing videos; ignores planned filenames", async () => {
    const board = fixture();
    const first = board.cards[0];
    first.fields.resolution.value = "768p横";
    board.cards = [
      first,
      ...["S0002", "S0003"].map((id) => ({
        ...first,
        id,
        fields: {
          ...first.fields,
          frameFile: { value: `${id}.png` },
          videoFile: { value: `${id}.mp4` },
        },
        videoInputs: [
          {
            param: "ref_image_0",
            tag: "<Picture 1>",
            reference: `${id}.png`,
            kind: "image" as const,
          },
        ],
      })),
    ];
    vi.spyOn(api, "generationVideoSources").mockResolvedValue([]);
    vi.spyOn(api, "media").mockImplementation(
      async (_handle, _document, ref) =>
        ({
          exists:
            (ref.endsWith(".png") && ref !== "S0002.png") ||
            ref === "S0003.mp4",
        }) as Awaited<ReturnType<typeof api.media>>,
    );
    const rows = await batchGenerationCandidates(
      "fixture",
      "01 测试.md",
      board,
      settings,
    );
    expect(rows.map((row) => row.shotId)).toEqual(
      board.cards.map((card) => card.id),
    );
    expect(rows[0]).toMatchObject({
      missing: [],
      hasVideo: false,
      apiName: active.name,
      previousResolution: "",
    });
    expect(rows[0].sourceTaskId).toBeUndefined();
    expect(batchItemResolution(rows[0])).toBe("");
    expect(batchItemResolution(rows[0], "768p横")).toBe("768p横");
    expect(rows[1].missing).toContain("S0002.png");
    expect(rows[2]).toMatchObject({
      missing: [ui.batch.unknownVideoApi],
      hasVideo: true,
    });
  });

  it("recognizes an existing historical video even when the current filename is a placeholder", async () => {
    vi.spyOn(api, "generationVideoSources").mockResolvedValue([
      {
        taskId: "previous",
        localFile: "previous.mp4",
        resolution: "480p横",
        provider: null,
      },
    ]);
    vi.spyOn(api, "media").mockImplementation(
      async (_handle, _document, ref) =>
        ({
          exists: ref.endsWith(".png") || ref === "previous.mp4",
        }) as Awaited<ReturnType<typeof api.media>>,
    );
    const rows = await batchGenerationCandidates(
      "fixture",
      "01 测试.md",
      fixture(),
      settings,
    );
    expect(rows[0]).toMatchObject({
      missing: [ui.batch.selectCurrentVideo],
      hasVideo: true,
    });
  });

  it("uses the selected older video API, not the latest history or active API", async () => {
    const board = fixture();
    const shot = board.cards[0];
    const provider = {
      profileId: historical.id,
      submitUrl: historical.submitUrl,
    };
    shot.fields.videoFile.value = "./selected.mp4";
    shot.fields.resolution.value = "768p横";
    shot.fields.videoPrompt.value = "使用当前分镜提示词。";
    vi.spyOn(api, "generationVideoSources").mockResolvedValue([
      {
        taskId: "latest",
        localFile: "latest.mp4",
        resolution: "768p横",
        provider: { profileId: active.id, submitUrl: active.submitUrl },
      },
      {
        taskId: "selected",
        localFile: "selected.mp4",
        resolution: "480p横(864*480)",
        provider,
      },
    ]);
    vi.spyOn(api, "media").mockImplementation(
      async (_handle, _document, ref) =>
        ({
          exists: true,
          path: ref.replace(/^\.\//, ""),
        }) as Awaited<ReturnType<typeof api.media>>,
    );
    const [row] = await batchGenerationCandidates(
      "fixture",
      "01.md",
      board,
      settings,
    );
    expect(row).toMatchObject({
      hasVideo: true,
      missing: [],
      sourceTaskId: "selected",
      apiName: historical.name,
      prompt: shot.fields.videoPrompt.value,
      previousResolution: "480p横(864*480)",
      seed: 803,
    });
    expect(batchItemResolution(row)).toBe("480p横(864*480)");
    expect(batchItemResolution(row, "768p横")).toBe("768p横(1376*768)");
    expect(batchItemResolution(row, "960p横")).toBe("");
    expect(
      batchResolutionOptions([
        row,
        {
          ...row,
          resolutions: AUTODL_RESOLUTION_PRESETS[0].resolutions.slice(),
        },
      ]),
    ).toEqual(["480p竖", "768p竖", "480p横", "768p横"]);
    const [unavailable] = await batchGenerationCandidates(
      "fixture",
      "01.md",
      board,
      {
        ...settings,
        profiles: [
          active,
          { ...historical, submitUrl: "https://example.test/replacement" },
        ],
      },
    );
    expect(unavailable).toMatchObject({
      missing: [ui.batch.restoreVideoApi],
      apiName: AUTODL_RESOLUTION_PRESETS[1].id,
    });
  });

  it.each(["", "planned-frame.png"])(
    "accepts mapped reference art without using the planned first frame (%j)",
    async (frameFile) => {
      const board = fixture();
      const shot = board.cards[0];
      shot.fields.frameFile.value = frameFile;
      shot.fields.videoPrompt.value = "沿用<Picture 1>中的街道布局。";
      shot.videoInputs = [
        {
          param: "ref_image_0",
          tag: "<Picture 1>",
          reference: "street.png",
          kind: "image",
        },
      ];
      vi.spyOn(api, "generationVideoSources").mockResolvedValue([]);
      const media = vi
        .spyOn(api, "media")
        .mockImplementation(
          async (_handle, _document, ref) =>
            ({ exists: ref === "street.png" }) as Awaited<
              ReturnType<typeof api.media>
            >,
        );
      const rows = await batchGenerationCandidates(
        "fixture",
        "01 测试.md",
        board,
        settings,
      );
      expect(rows[0]).toMatchObject({
        missing: [],
        hasVideo: false,
        prompt: shot.fields.videoPrompt.value,
        imageRefs: ["street.png"],
      });
      expect(media).not.toHaveBeenCalledWith(
        "fixture",
        "01 测试.md",
        frameFile,
      );
    },
  );

  it("keeps incomplete shots visible and reports missing prompt, audio and invalid duration", async () => {
    const board = fixture();
    const shot = board.cards[0];
    shot.fields.frameFile.value = "";
    shot.fields.videoPrompt.value = "";
    shot.fields.duration.value = "16";
    shot.videoInputs.push({
      param: "ref_audio_0",
      tag: "<Audio 1>",
      reference: "voice.wav",
      kind: "audio",
    });
    vi.spyOn(api, "generationVideoSources").mockResolvedValue([]);
    vi.spyOn(api, "media").mockImplementation(
      async (_handle, _document, ref) => {
        if (ref === "voice.wav") throw new Error("unreadable fixture");
        return { exists: ref.endsWith(".png") } as Awaited<
          ReturnType<typeof api.media>
        >;
      },
    );
    const rows = await batchGenerationCandidates(
      "fixture",
      "01 测试.md",
      board,
      settings,
    );
    expect(rows).toHaveLength(1);
    expect(rows[0].missing).toEqual([
      ui.batch.missingPrompt,
      ui.batch.invalidDuration,
      "voice.wav",
    ]);
  });

  it("does not count deleted historical video files as existing videos", async () => {
    vi.spyOn(api, "generationVideoSources").mockResolvedValue([
      {
        taskId: "deleted",
        localFile: "deleted.mp4",
        resolution: "480p横",
        provider: null,
      },
    ]);
    vi.spyOn(api, "media").mockImplementation(
      async (_handle, _document, ref) =>
        ({ exists: ref.endsWith(".png") }) as Awaited<
          ReturnType<typeof api.media>
        >,
    );
    const rows = await batchGenerationCandidates(
      "fixture",
      "01 测试.md",
      fixture(),
      settings,
    );
    expect(rows[0]).toMatchObject({ missing: [], hasVideo: false });
  });

  it("scopes batch candidates to Wan model family with 2..45s/-1 duration and @图/@音频 checks", async () => {
    const wanProfile = {
      ...qianwenApiProfile("wan-active", QIANWEN_PRESETS[0]),
      hasAuthorization: true,
    };
    const mixedSettings = {
      schemaVersion: 2,
      providers: [],
      profiles: [active, wanProfile],
      activeProfileId: active.id,
      activeProfileIds: { h3: active.id, wan: wanProfile.id },
      defaultResolution: "720P横(16:9)",
    };
    const board = fixture();
    const first = board.cards[0];
    first.fields.duration.value = "24";
    first.fields.resolution.value = "720p横";
    first.fields.videoPrompt.value = "以 @图1 作为首帧，使用 @音频1 音色。";
    first.videoInputs = [
      {
        param: "reference_image",
        tag: "@图1",
        reference: "frame.png",
        kind: "image",
      },
      {
        param: "reference_audio",
        tag: "@音频1",
        reference: "voice.wav",
        kind: "audio",
      },
    ];
    const invalid = {
      ...first,
      id: "S0002",
      fields: {
        ...first.fields,
        duration: { value: "1" },
        videoPrompt: { value: "引用了不存在的 @图2。" },
      },
    };
    board.cards = [first, invalid];
    vi.spyOn(api, "generationVideoSources").mockResolvedValue([]);
    vi.spyOn(api, "media").mockImplementation(
      async (_handle, _document, ref) =>
        ({ exists: ref === "frame.png" || ref === "voice.wav" }) as Awaited<
          ReturnType<typeof api.media>
        >,
    );
    const rows = await batchGenerationCandidates(
      "fixture",
      "0001 测试.md",
      board,
      mixedSettings,
      "wan",
    );
    expect(rows[0]).toMatchObject({
      missing: [],
      apiName: wanProfile.name,
      duration: 24,
      seed: null,
      taskMode: "reference",
    });
    expect(batchItemResolution(rows[0], "720P横")).toBe("720P横(16:9)");
    expect(rows[1].missing).toContain(
      ui.generation.invalidRangeDuration(2, 45, true),
    );
    expect(rows[1].missing).toContain(
      `${ui.batch.missingPromptReference} @图2`,
    );
  });

  it("supports overriding the batch route across platforms within the same model family", async () => {
    const xyqH3 = {
      ...xiaoyunqueApiProfile("xyq-h3", XIAOYUNQUE_PRESETS[0], "p-xyq"),
      hasAuthorization: true,
    };
    const crossSettings = {
      schemaVersion: 2,
      providers: [
        {
          id: "p-xyq",
          name: "小云雀主账号",
          platform: "xiaoyunque" as const,
          baseUrl: "https://xyq.jianying.com",
          hasAuthorization: true,
        },
      ],
      profiles: [active, xyqH3],
      activeProfileId: active.id,
      activeProfileIds: { h3: active.id },
      defaultResolution: "480p横",
    };
    const board = fixture();
    board.cards[0].fields.resolution.value = "720p横";
    vi.spyOn(api, "generationVideoSources").mockResolvedValue([]);
    vi.spyOn(api, "media").mockImplementation(
      async (_handle, _document, ref) =>
        ({ exists: ref.endsWith(".png") }) as Awaited<
          ReturnType<typeof api.media>
        >,
    );
    const rows = await batchGenerationCandidates(
      "fixture",
      "01 测试.md",
      board,
      crossSettings,
      "h3",
      xyqH3.id,
    );
    expect(rows[0].apiName).toBe("[小云雀主账号] MiniMax-H3（VIP）");
    expect(rows[0].resolutions).toContain("720p横(16:9)");
  });
});

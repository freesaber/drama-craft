import { describe, expect, it } from "vitest";
import {
  generationPromptIssues,
  hasSelectedVideo,
  inferWanTaskMode,
  isValidDurationForOptions,
  prepareGenerationSelection,
  regenerationSelections,
  replayGenerationReferences,
  shotAudioInputs,
  shotGenerationPayload,
  shotImageInputs,
  sourceReferenceTag,
} from "./generationInputs";
import type { EpisodeData, ShotCard, SourceField } from "./types";

const field = (value: string): SourceField => ({ value });

function card(partial: {
  id: string;
  title?: string;
  videoPrompt?: string;
  duration?: string;
  resolution?: string;
  frameFile?: string;
  videoFile?: string;
  videoInputs?: ShotCard["videoInputs"];
}): ShotCard {
  return {
    id: partial.id,
    title: partial.title ?? "",
    offset: 0,
    line: 1,
    end: 10,
    headingEnd: 1,
    depth: 2,
    fields: {
      title: field(""),
      story: field(""),
      framePrompt: field(""),
      videoPrompt: field(partial.videoPrompt ?? ""),
      duration: field(partial.duration ?? "5"),
      resolution: field(partial.resolution ?? "768p竖(768*1376)"),
      frameFile: field(partial.frameFile ?? ""),
      videoFile: field(partial.videoFile ?? ""),
    },
    frameAssets: [],
    tempAssets: [],
    videoInputs: partial.videoInputs ?? [],
    references: [],
    diagnostics: [],
  };
}

const episode: EpisodeData = {
  format: "v1",
  title: "测试",
  summary: "",
  characters: [],
  assets: [],
  dialogues: [],
  castByShot: {},
  diagnostics: [],
};

describe("generationInputs", () => {
  it("does not auto-add episode materials to a shot without a shot material mapping", () => {
    const episodeData: EpisodeData = {
      ...episode,
      assets: [
        {
          id: "A0001",
          name: "渡口",
          kind: "场景",
          reference: "scene.png",
          note: "",
          prompt: "",
        },
      ],
      characters: [
        {
          id: "C0001",
          name: "旅人",
          description: "",
          image: "traveler.png",
          imagePrompt: "",
          voice: "traveler.wav",
        },
      ],
      castByShot: { S0001: ["C0001"] },
    };

    expect(shotImageInputs(card({ id: "S0001" }), episodeData)).toEqual([
      { reference: "traveler.png", label: "旅人" },
    ]);
  });

  it("shows current materials and restores historical checked states", () => {
    const images = ["frame.png", "scene.png", "alice.png", "spider.png"].map(
      (reference, index) => ({
        reference,
        label: `Picture ${index + 1}`,
      }),
    );
    const audios = [
      { reference: "narrator.wav", label: "Audio 1" },
      { reference: "alice.wav", label: "Audio 2" },
    ];

    expect(
      regenerationSelections(images, audios, {
        imageRefs: ["frame.png", "scene.png", "spider.png"],
        audioRefs: ["narrator.wav"],
      }),
    ).toEqual({
      images: [true, true, false, true],
      audios: [true, false],
    });

    expect(
      regenerationSelections(images, audios, {
        imageRefs: [],
        audioRefs: [],
      }),
    ).toEqual({
      images: [true, true, true, true],
      audios: [true, true],
    });
  });

  it("reuses recorded generation references and falls back for legacy history", () => {
    expect(
      replayGenerationReferences(
        { imageRefs: ["chosen-frame.png"], audioRefs: [] },
        ["current-frame.png"],
        ["current-voice.wav"],
      ),
    ).toEqual({ imageRefs: ["chosen-frame.png"], audioRefs: [] });

    expect(
      replayGenerationReferences(
        { imageRefs: [], audioRefs: [] },
        ["current-frame.png", "current-role.png"],
        ["current-voice.wav"],
      ),
    ).toEqual({
      imageRefs: ["current-frame.png", "current-role.png"],
      audioRefs: ["current-voice.wav"],
    });
  });

  it("removes an unchecked declaration and compacts later picture labels", () => {
    const prepared = prepareGenerationSelection(
      "<Picture 1>：首帧。\n<Picture 2>：场景。\n<Picture 3>：艾莉丝外貌。\n<Picture 4>：蜘蛛外貌。\n\n蜘蛛沿小径走出。",
      ["frame.png", "scene.png", "alice.png", "spider.png"].map(
        (reference, index) => ({ reference, label: `Picture ${index + 1}` }),
      ),
      [],
      [true, true, false, true],
      [],
    );

    expect(prepared.imageRefs).toEqual([
      "frame.png",
      "scene.png",
      "spider.png",
    ]);
    expect(prepared.prompt).toContain("<Picture 3>：蜘蛛外貌。");
    expect(prepared.prompt).not.toContain("艾莉丝外貌");
    expect(prepared.prompt).not.toContain("<Picture 4>");
    expect(generationPromptIssues(prepared.prompt, 3, 0)).toEqual([]);
  });

  it("marks references that remain after their material is unchecked", () => {
    const prepared = prepareGenerationSelection(
      "<Picture 1>：首帧。\n<Picture 2>：艾莉丝外貌。\n艾莉丝外貌沿用<Picture 2>。",
      [
        { reference: "frame.png", label: "Picture 1" },
        { reference: "alice.png", label: "Picture 2" },
      ],
      [],
      [true, false],
      [],
    );

    expect(prepared.prompt).toContain("艾莉丝外貌沿用⟦已取消 Picture 2⟧");
    expect(generationPromptIssues(prepared.prompt, 1, 0)).toEqual([
      { tag: "<Picture 2>", kind: "cancelled-reference" },
    ]);
  });

  it("detects missing video and builds payload from frame", () => {
    const shot = card({
      id: "S001",
      videoPrompt: "镜头推进",
      frameFile: "frame.png",
    });
    expect(hasSelectedVideo(shot, false)).toBe(false);
    expect(shotImageInputs(shot, episode)).toEqual([
      { reference: "frame.png", label: "首帧" },
    ]);
    expect(shotGenerationPayload(shot, episode)?.shotId).toBe("S001");
  });

  it("does not treat a planned video filename as already generated", () => {
    const shot = card({
      id: "S009",
      videoPrompt: "宿舍夜思",
      frameFile: "01 首帧_S009.png",
      videoFile: "01 S009.mp4",
    });
    expect(hasSelectedVideo(shot, false)).toBe(false);
    expect(hasSelectedVideo(shot, true)).toBe(true);
    expect(shotGenerationPayload(shot, episode)?.shotId).toBe("S009");
  });

  it("maps short resolution labels onto the current API list", () => {
    const shot = card({
      id: "S009",
      videoPrompt: "宿舍夜思",
      frameFile: "01 首帧_S009.png",
      resolution: "480p横",
    });
    expect(
      shotGenerationPayload(shot, episode, {
        resolutions: ["480p竖(480*864)", "480p横(864*480)"],
        defaultResolution: "480p竖(480*864)",
      })?.resolution,
    ).toBe("480p横(864*480)");
  });

  it("snapshots the configured seed for batch generation and preserves an empty seed", () => {
    const shot = card({
      id: "S009",
      videoPrompt: "向前走",
      frameFile: "frame.png",
    });
    expect(
      shotGenerationPayload(shot, episode, { defaultSeed: "803" })?.seed,
    ).toBe(803);
    expect(
      shotGenerationPayload(shot, episode, { defaultSeed: "0" })?.seed,
    ).toBe(0);
    expect(
      shotGenerationPayload(shot, episode, { defaultSeed: "" })?.seed,
    ).toBeNull();
  });

  it("rejects cards without prompt or images", () => {
    expect(
      shotGenerationPayload(card({ id: "S002", videoPrompt: "" }), episode),
    ).toBeNull();
  });

  it("handles Qianwen HappyWan @图/@音频 renumbering without @图1/@图10 collisions", () => {
    const images = Array.from({ length: 10 }, (_, idx) => ({
      reference: `img_${idx + 1}.png`,
      label: `@图${idx + 1}`,
    }));
    const audios = [
      { reference: "v1.wav", label: "@音频1" },
      { reference: "v2.mp3", label: "@音频2" },
    ];
    const selectedImages = images.map((_, idx) => idx !== 1); // drop @图2
    const selectedAudios = [false, true]; // drop @音频1
    const prompt = [
      "- @图1：首帧画面。",
      "- @图2：移除的角色图。",
      "- @图10：远景道具图。",
      "- @音频1：移除音色。",
      "- @音频2：保留音色。",
      "以 @图1 作为首帧，保留 @图10 的纹路，使用 @音频2 音色说：「走吧。」",
    ].join("\n");

    const prepared = prepareGenerationSelection(
      prompt,
      images,
      audios,
      selectedImages,
      selectedAudios,
      "qianwen",
    );
    expect(prepared.imageRefs).toHaveLength(9);
    expect(prepared.audioRefs).toEqual(["v2.mp3"]);
    expect(prepared.prompt).toContain("以 @图1 作为首帧");
    expect(prepared.prompt).toContain("保留 @图9 的纹路");
    expect(prepared.prompt).toContain("使用 @音频1 音色");
    expect(prepared.prompt).not.toContain("@图10");
    expect(prepared.prompt).not.toContain("@音频2");
    expect(generationPromptIssues(prepared.prompt, 9, 1, "qianwen")).toEqual(
      [],
    );
    expect(
      generationPromptIssues("引用 @图3 和 @音频2", 2, 1, "qianwen"),
    ).toEqual([
      { tag: "@图3", kind: "missing-reference" },
      { tag: "@音频2", kind: "missing-reference" },
    ]);
  });

  it("infers HappyWan task mode and supports 2..45s / -1 duration without seed", () => {
    const ffShot = card({
      id: "S001",
      videoPrompt: "镜头缓慢推进。",
      duration: "-1",
      resolution: "720p横",
      videoInputs: [
        {
          param: "first_frame",
          tag: "@图1",
          reference: "0001 首帧_S001.png",
          kind: "image",
        },
      ],
    });
    expect(inferWanTaskMode(ffShot, 1, 0)).toBe("first_frame");
    const ffPayload = shotGenerationPayload(ffShot, episode, {
      platformType: "qianwen",
      resolutions: ["720P横(16:9)"],
      defaultSeed: "999",
    });
    expect(ffPayload).toMatchObject({
      duration: -1,
      resolution: "720P横(16:9)",
      seed: null,
      taskMode: "first_frame",
    });

    const refShot = card({
      id: "S002",
      videoPrompt: "以 @图1 作为首帧，使用 @音频1 音色。",
      duration: "30",
      resolution: "1080P竖(9:16)",
      videoInputs: [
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
      ],
    });
    expect(shotImageInputs(refShot, episode, 50, "qianwen")).toEqual([
      { reference: "frame.png", label: "@图1" },
    ]);
    expect(shotAudioInputs(refShot, episode, 10, "qianwen")).toEqual([
      { reference: "voice.wav", label: "@音频1" },
    ]);
    const refPayload = shotGenerationPayload(refShot, episode, {
      platformType: "qianwen",
      resolutions: ["1080P竖(9:16)"],
    });
    expect(refPayload).toMatchObject({
      duration: 30,
      taskMode: "reference",
      seed: null,
    });
  });

  it("handles h3 vs seedance prompt dialects and option-based duration limits", () => {
    expect(
      isValidDurationForOptions(30, {
        minDuration: 2,
        maxDuration: 30,
        supportsAutoDuration: false,
      }),
    ).toBe(true);
    expect(
      isValidDurationForOptions(-1, {
        minDuration: 2,
        maxDuration: 30,
        supportsAutoDuration: false,
      }),
    ).toBe(false);

    const sdPrepared = prepareGenerationSelection(
      "以 @图片1 为首帧，参考 @图片2 外貌，使用 @音频1 音色。",
      [
        { reference: "frame.png", label: "@图1" },
        { reference: "role_drop.png", label: "@图2" },
        { reference: "role_keep.png", label: "@图3" },
      ],
      [{ reference: "voice.mp3", label: "@音频1" }],
      [true, false, true],
      [true],
      "seedance",
    );
    expect(sdPrepared.prompt).toBe(
      "以 @图1 为首帧，参考 ⟦已取消 图 2⟧ 外貌，使用 @音频1 音色。",
    );
    expect(sdPrepared.imageRefs).toEqual(["frame.png", "role_keep.png"]);
    expect(generationPromptIssues(sdPrepared.prompt, 2, 1, "seedance")).toEqual(
      [{ tag: "@图2", kind: "cancelled-reference" }],
    );
    expect(
      generationPromptIssues("参考 @图片3 和 @音频2", 2, 1, "seedance"),
    ).toEqual([
      { tag: "@图3", kind: "missing-reference" },
      { tag: "@音频2", kind: "missing-reference" },
    ]);
  });

  it("shows original mapping labels and flags unmapped or ambiguous source slots before renumbering", () => {
    const images = [
      { reference: "frame.png", label: "@图片3" },
      { reference: "role.png", label: "@图10" },
      { reference: "prop.png", label: "@图片10" },
    ];
    const audios = [{ reference: "voice.wav", label: "@音频4" }];
    expect(sourceReferenceTag(images[0], "Picture", 0, "seedance")).toBe(
      "@图3",
    );
    expect(sourceReferenceTag(audios[0], "Audio", 0, "seedance")).toBe(
      "@音频4",
    );

    const prepared = prepareGenerationSelection(
      "参考 @图1、@图片3、@图10，音色使用 @音频4。",
      images,
      audios,
      [],
      [],
      "seedance",
    );
    expect(prepared.prompt).toBe(
      "参考 ⟦未匹配 图 1⟧、@图1、⟦未匹配 图 10⟧，音色使用 @音频1。",
    );
    expect(generationPromptIssues(prepared.prompt, 3, 1, "seedance")).toEqual([
      { tag: "@图1", kind: "missing-reference" },
      { tag: "@图10", kind: "missing-reference" },
    ]);
  });
});

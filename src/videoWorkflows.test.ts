import { describe, expect, it } from "vitest";
import {
  AUTODL_RESOLUTION_PRESETS,
  HAPPYWAN_DEFAULT_RESOLUTIONS,
  PROJECT_VIDEO_MODELS,
  QIANWEN_PRESETS,
  XIAOYUNQUE_PRESETS,
  activeRouteIdForModel,
  addDaysToIsoDate,
  audioApiProfile,
  autodlApiProfile,
  autodlPresetValues,
  buildXiaoyunqueResolutionsJson,
  detectAutodlPreset,
  extractXiaoyunqueResolutionMatrix,
  fillEmptyAutodlPreset,
  compactResolutionsJson,
  formatResolutionsJson,
  alignResolutionOption,
  matchConfiguredResolution,
  migrateApiProfile,
  migrateGenerationSettings,
  normalizeProjectVideoModel,
  optionsFromProfile,
  parseHappyWanResolution,
  parseResolutionsJson,
  parseXiaoyunqueResolution,
  profileForVideoBinding,
  providerKeyExpiryStatus,
  qianwenApiProfile,
  resolutionLabelKey,
  routeSupportsModel,
  routesForModel,
  videoApiName,
  xiaoyunqueApiProfile,
} from "./videoWorkflows";

describe("videoWorkflows", () => {
  it("uses the matching configuration name and never displays the full address", () => {
    const original = {
      ...autodlApiProfile("original", AUTODL_RESOLUTION_PRESETS[0]),
      name: "试片模型",
    };
    const binding = { profileId: original.id, submitUrl: original.submitUrl };
    const renamed = { ...original, submitUrl: "https://example.test/new" };
    expect(
      videoApiName(binding.submitUrl, profileForVideoBinding([original], binding)),
    ).toBe(original.name);
    expect(
      videoApiName(binding.submitUrl, profileForVideoBinding([renamed], binding)),
    ).toBe(AUTODL_RESOLUTION_PRESETS[0].id);
    expect(videoApiName(undefined, undefined)).toBe("");
  });

  it("adds and migrates H3 803 with its exact resolution enum and numeric seed", () => {
    const preset = AUTODL_RESOLUTION_PRESETS.find(
      (item) => item.id === "minimax_h3_803",
    )!;
    const profile = autodlApiProfile("803", preset);
    expect(profile.submitUrl).toBe(
      "https://autodl.art/api/v1/comfyui/comfyui_workflow/minimax_h3_803",
    );
    expect(profile.queryUrl).toBe(
      "https://autodl.art/api/v1/comfyui/comfyui_workflow/result/{task_id}",
    );
    expect(profile.hasAuthorization).toBe(false);
    const options = optionsFromProfile(profile);
    expect(options.defaultSeed).toBe("803");
    expect(options.resolutions).toEqual([
      "480p竖(480*864)",
      "768p竖(768*1376)",
      "1088p竖(1088*1920)",
      "1440p竖(1440*2560)",
      "480p横(864*480)",
      "768p横(1376*768)",
      "1088p横(1920*1088)",
      "1440p横(2560*1440)",
    ]);
    expect(matchConfiguredResolution("1088p横", options.resolutions)).toBe(
      "1088p横(1920*1088)",
    );
    expect(
      fillEmptyAutodlPreset({ ...profile, resolutions: "", defaultSeed: "" }),
    ).toEqual(profile);
    expect(
      migrateApiProfile({
        id: "803",
        name: "自定义名称",
        baseUrl: profile.submitUrl,
      }),
    ).toMatchObject({
      resolutions: profile.resolutions,
      defaultSeed: "803",
      queryUrl: profile.queryUrl,
    });
    const custom = {
      ...profile,
      resolutions: '["768p横(1376*768)"]',
      defaultSeed: "42",
    };
    expect(migrateApiProfile(custom)).toMatchObject(custom);
  });

  it.each([
    ["minimax_h3_zm_u30", "548628410878779"],
    ["minimax_h3_zm_u24", "683072603085674"],
    ["minimax_h3_image_audio_to_video_v2_15s", "731242627237534"],
  ])("offers and migrates %s with the standard resolutions", (workflow, seed) => {
    const preset = AUTODL_RESOLUTION_PRESETS.find((item) => item.id === workflow)!;
    const profile = autodlApiProfile(workflow, preset);
    expect(profile.name).toBe(workflow);
    expect(profile.submitUrl).toBe(
      `https://autodl.art/api/v1/comfyui/comfyui_workflow/${workflow}`,
    );
    expect(profile.queryUrl).toBe(
      "https://autodl.art/api/v1/comfyui/comfyui_workflow/result/{task_id}",
    );
    expect(profile.hasAuthorization).toBe(false);
    expect(parseResolutionsJson(profile.resolutions)).toEqual([
      "480p横", "480p竖", "768p横", "768p竖", "960p横", "960p竖",
    ]);
    expect(profile.defaultSeed).toBe(seed);
    expect(
      migrateApiProfile({ id: workflow, baseUrl: profile.submitUrl }),
    ).toMatchObject({ resolutions: profile.resolutions, defaultSeed: seed });
  });

  it("maps resolution between U30 and 803 without changing tier or orientation", () => {
    const standard = AUTODL_RESOLUTION_PRESETS.find((p) => p.id === "minimax_h3_zm_u30")!.resolutions;
    const h3_803 = AUTODL_RESOLUTION_PRESETS.find((p) => p.id === "minimax_h3_803")!.resolutions;
    expect(alignResolutionOption("768p横", h3_803)).toBe("768p横(1376*768)");
    expect(alignResolutionOption("768p竖(768*1376)", standard)).toBe("768p竖");
    expect(alignResolutionOption("960p横", h3_803)).toBeNull();
    expect(alignResolutionOption("1088p竖(1088*1920)", standard)).toBeNull();
  });

  it("parses resolution JSON lists", () => {
    const compact = formatResolutionsJson(
      AUTODL_RESOLUTION_PRESETS[0].resolutions,
    );
    expect(parseResolutionsJson(compact)).toEqual([
      ...AUTODL_RESOLUTION_PRESETS[0].resolutions,
    ]);
    expect(compactResolutionsJson(`[\n  "480p横(864*480)"\n]`)).toBe(
      '["480p横(864*480)"]',
    );
  });

  it("detects autodl presets from profile name or submit url", () => {
    expect(
      detectAutodlPreset({
        name: "minimax_h3_zm_u30",
        submitUrl: "",
      })?.id,
    ).toBe("minimax_h3_zm_u30");
    expect(
      autodlPresetValues({
        type: "autodl",
        name: "A",
        submitUrl:
          "https://autodl.art/api/v1/comfyui/comfyui_workflow/minimax_h3_zm_u30",
        resolutions: "",
        defaultSeed: "",
      })?.defaultSeed,
    ).toBe("548628410878779");
  });

  it("does not overwrite saved autodl preset fields", () => {
    const saved = fillEmptyAutodlPreset({
      id: "1",
      name: "minimax_h3_zm_u30",
      type: "autodl",
      providerId: "p-autodl",
      modelFamilies: ["h3"],
      submitUrl:
        "https://autodl.art/api/v1/comfyui/comfyui_workflow/minimax_h3_zm_u30",
      queryUrl:
        "https://autodl.art/api/v1/comfyui/comfyui_workflow/result/{task_id}",
      resolutions: '["768p横(1376*768)"]',
      defaultSeed: "999",
      hasAuthorization: true,
    });
    expect(saved.resolutions).toBe('["768p横(1376*768)"]');
    expect(saved.defaultSeed).toBe("999");
  });

  it("maps document resolution labels onto the active API list", () => {
    const list = ["480p横(864*480)", "480p竖(480*864)", "1080p横(1920*1088)"];
    expect(resolutionLabelKey("480p横(864*480)")).toBe("480p横");
    expect(alignResolutionOption("480p横", list)).toBe("480p横(864*480)");
    expect(alignResolutionOption("480p横(864*480)", ["480p横"])).toBe("480p横");
    expect(alignResolutionOption("999p", list)).toBeNull();
    expect(matchConfiguredResolution("480p横", list, list[0])).toBe(
      "480p横(864*480)",
    );
    expect(matchConfiguredResolution("480p竖(480*864)", list, list[0])).toBe(
      "480p竖(480*864)",
    );
    expect(matchConfiguredResolution("", list, "480p横(864*480)")).toBe(
      "480p横(864*480)",
    );
    expect(matchConfiguredResolution("1080p横", list, list[0])).toBe(
      "1080p横(1920*1088)",
    );
    expect(matchConfiguredResolution("480p横(864*480)", ["480p横"], "x")).toBe(
      "480p横",
    );
    expect(matchConfiguredResolution("999p", list, list[0])).toBe(list[0]);
  });

  it("builds options from configured profile", () => {
    const options = optionsFromProfile({
      id: "1",
      name: "自定义",
      type: "autodl",
      providerId: "p-autodl",
      modelFamilies: ["h3"],
      submitUrl: "https://example.test/submit",
      queryUrl: "https://example.test/result/{task_id}",
      resolutions: formatResolutionsJson(
        ["1080p横(1920*1088)"],
      ),
      defaultSeed: "757947932117433",
      hasAuthorization: true,
    });
    expect(options.resolutions).toContain("1080p横(1920*1088)");
    expect(options.defaultSeed).toBe("757947932117433");
  });

  it("migrates legacy baseUrl profiles", () => {
    const profile = migrateApiProfile({
      id: "legacy",
      name: "旧",
      baseUrl:
        "https://autodl.art/api/v1/comfyui/comfyui_workflow/minimax_h3_zm_u30",
      hasAuthorization: true,
    });
    expect(profile.type).toBe("autodl");
    expect(profile.submitUrl).toContain("minimax_h3_zm_u30");
    expect(profile.queryUrl).toContain("{task_id}");
    expect(parseResolutionsJson(profile.resolutions)).toContain(
      "960p横",
    );
    expect(profile.defaultSeed).toBe("548628410878779");
  });

  it("migrates generation settings payload", () => {
    const settings = migrateGenerationSettings({
      activeProfileId: "a",
      profiles: [
        {
          id: "a",
          name: "A",
          baseUrl: "https://autodl.art",
          hasAuthorization: false,
        },
      ],
    });
    expect(settings.profiles[0].submitUrl).toBe("https://autodl.art");
    expect(settings.profiles[0].queryUrl).toContain("result/{task_id}");
  });

  it("supports h3, wan, and seedance project model families", () => {
    expect(
      PROJECT_VIDEO_MODELS.map((item) => [item.id, item.supported]),
    ).toEqual([
      ["h3", true],
      ["wan", true],
      ["seedance", true],
    ]);
    expect(normalizeProjectVideoModel("h3")).toBe("h3");
    expect(normalizeProjectVideoModel("wan")).toBe("wan");
    expect(normalizeProjectVideoModel("seedance")).toBe("seedance");
    expect(normalizeProjectVideoModel(undefined)).toBe("h3");
  });

  it("builds Qianwen and Xiaoyunque presets and supports cross-platform model-family routing", () => {
    const payg = qianwenApiProfile(
      "wan-1",
      QIANWEN_PRESETS[1],
      "p-qw-payg",
      "https://maas.qianwenaiapi.com/api/v1",
    );
    expect(payg.type).toBe("qianwen");
    expect(payg.model).toBe("happywan-prime");
    expect(payg.submitUrl).toBe(
      "https://maas.qianwenaiapi.com/api/v1/services/aigc/video-generation/video-synthesis",
    );
    expect(payg.audio).toBe(true);
    expect(payg.watermark).toBe(false);

    const tokenPlan = qianwenApiProfile(
      "wan-sp",
      QIANWEN_PRESETS[0],
      "p-qw-sp",
      "https://token-plan.maas.qianwenaiapi.com/api/v1",
    );
    expect(tokenPlan.submitUrl).toContain("token-plan.maas.qianwenaiapi.com");

    const xyqH3 = xiaoyunqueApiProfile(
      "xyq-h3",
      XIAOYUNQUE_PRESETS.find((p) => p.model === "MiniMax-H3")!,
      "p-xyq",
      "https://xyq.jianying.com",
    );
    expect(xyqH3.type).toBe("xiaoyunque");
    expect(xyqH3.model).toBe("MiniMax-H3");
    expect(xyqH3.modelFamilies).toEqual(["h3"]);
    expect(xyqH3.uploadUrl).toBe("https://xyq.jianying.com/api/biz/v1/skill/upload_file");

    const xyqSeedance = xiaoyunqueApiProfile(
      "xyq-sd",
      XIAOYUNQUE_PRESETS.find((p) => p.model === "Seedance_2.5")!,
      "p-xyq",
      "https://xyq.jianying.com",
    );
    const sdOptions = optionsFromProfile(xyqSeedance, "seedance");
    expect(sdOptions.platformType).toBe("xiaoyunque");
    expect(sdOptions.maxImages).toBe(30);
    expect(sdOptions.maxAudios).toBe(10);
    expect(sdOptions.maxDuration).toBe(30);

    const options = optionsFromProfile(payg, "wan");
    expect(options.platformType).toBe("qianwen");
    expect(options.maxImages).toBe(50);
    expect(options.maxAudios).toBe(10);
    expect(options.minDuration).toBe(2);
    expect(options.maxDuration).toBe(45);
    expect(options.supportsSeed).toBe(false);
    expect(options.supportsAutoDuration).toBe(true);
    expect(options.defaultResolution).toBe("720P横(16:9)");

    expect(parseHappyWanResolution("720P横(16:9)")).toEqual({
      resolution: "720P",
      ratio: "16:9",
    });
    expect(parseXiaoyunqueResolution("720p横(16:9)")).toEqual({
      resolution: "720p",
      ratio: "16:9",
    });
    expect(parseXiaoyunqueResolution("720p自适应(adaptive)")).toBeNull();
    expect(alignResolutionOption("720p横", HAPPYWAN_DEFAULT_RESOLUTIONS)).toBe(
      "720P横(16:9)",
    );
    expect(
      alignResolutionOption("720P(16:9)", HAPPYWAN_DEFAULT_RESOLUTIONS),
    ).toBe("720P横(16:9)");
    expect(alignResolutionOption("1080P", HAPPYWAN_DEFAULT_RESOLUTIONS)).toBe(
      "1080P自适应(adaptive)",
    );

    const h3 = autodlApiProfile("h3-1", AUTODL_RESOLUTION_PRESETS[0], "p-autodl");
    const migrated = migrateGenerationSettings({
      activeProfileId: h3.id,
      activeProfileIds: { autodl: h3.id, qianwen: payg.id },
      profiles: [
        h3 as unknown as Record<string, unknown>,
        xyqH3 as unknown as Record<string, unknown>,
        {
          ...(payg as unknown as Record<string, unknown>),
          audio: false,
          watermark: true,
        },
        xyqSeedance as unknown as Record<string, unknown>,
      ],
    });
    // Both AutoDL H3 and Xiaoyunque MiniMax-H3 are returned for "h3" projects!
    expect(routesForModel(migrated, "h3").map((p) => p.id)).toEqual([
      "h3-1",
      "xyq-h3",
    ]);
    expect(routesForModel(migrated, "wan").map((p) => p.id)).toEqual([
      "wan-1",
    ]);
    expect(routesForModel(migrated, "seedance").map((p) => p.id)).toEqual([
      "xyq-sd",
    ]);
    expect(activeRouteIdForModel(migrated, "h3")).toBe("h3-1");
    expect(activeRouteIdForModel(migrated, "wan")).toBe("wan-1");
    expect(activeRouteIdForModel(migrated, "seedance")).toBe("xyq-sd");
    const restoredWan = routesForModel(migrated, "wan")[0];
    expect(restoredWan.model).toBe("happywan-prime");
    expect(restoredWan.audio).toBe(false);
    expect(restoredWan.watermark).toBe(true);
  });

  it("never treats audio routes as video routes for any model family", () => {
    const audio = audioApiProfile(
      "audio-1",
      "默认音频 API",
      "autodl",
      "p-autodl",
      "https://autodl.art",
    );
    expect(routeSupportsModel(audio, "h3")).toBe(false);
    expect(routeSupportsModel(audio, "wan")).toBe(false);
    expect(routeSupportsModel(audio, "seedance")).toBe(false);
    const settings = migrateGenerationSettings({
      activeProfileId: "",
      activeProfileIds: {},
      profiles: [audio as unknown as Record<string, unknown>],
    });
    expect(routesForModel(settings, "h3")).toEqual([]);
    expect(activeRouteIdForModel(settings, "h3")).toBe("");
  });

  it("builds and extracts Xiaoyunque resolution x ratio matrix cleanly", () => {
    const json = buildXiaoyunqueResolutionsJson(
      ["480p", "720p"],
      ["16:9", "9:16", "1:1"],
    );
    expect(JSON.parse(json)).toEqual([
      "480p横(16:9)",
      "720p横(16:9)",
      "480p竖(9:16)",
      "720p竖(9:16)",
      "480p(1:1)",
      "720p(1:1)",
    ]);
    expect(extractXiaoyunqueResolutionMatrix(json)).toEqual({
      resolutions: ["480p", "720p"],
      ratios: ["16:9", "9:16", "1:1"],
    });
    expect(buildXiaoyunqueResolutionsJson([], ["16:9"])).toBe("");
  });

  it("computes provider key expiry status and quick TTL dates", () => {
    const today = new Date(2026, 11, 21); // 2026-12-21
    expect(addDaysToIsoDate(7, today)).toBe("2026-12-28");
    expect(addDaysToIsoDate(30, today)).toBe("2027-01-20");
    expect(providerKeyExpiryStatus("", today)).toEqual({ state: "none" });
    expect(providerKeyExpiryStatus("2026-12-20", today)).toEqual({
      state: "expired",
      date: "2026-12-20",
      daysOverdue: 1,
    });
    expect(providerKeyExpiryStatus("2026-12-21", today)).toEqual({
      state: "expiring",
      date: "2026-12-21",
      daysLeft: 0,
    });
    expect(providerKeyExpiryStatus("2026-12-24", today)).toEqual({
      state: "expiring",
      date: "2026-12-24",
      daysLeft: 3,
    });
    expect(providerKeyExpiryStatus("2026-12-25", today)).toEqual({
      state: "valid",
      date: "2026-12-25",
      daysLeft: 4,
    });
  });
});

import { describe, expect, it } from "vitest";
import { formatResolutionDisplay, isManualUploadRecord } from "./taskDisplay";

describe("taskDisplay", () => {
  it("marks manually uploaded videos as 手动 without showing guessed resolution", () => {
    const record = {
      taskId: "t1",
      localFile: "制作/0001_S0002_upload_20261223-112648.mp4",
      platform: null,
      model: null,
      provider: null,
      tier: "manual",
      resolution: "720P横(16:9)",
    };
    expect(isManualUploadRecord(record)).toBe(true);
    expect(formatResolutionDisplay(record)).toEqual({
      isManual: true,
      badge: "手动",
      detail: "",
    });
  });

  it("shows 480P / 720P badge for generated records even without provider metadata", () => {
    const record = {
      taskId: "t2",
      localFile: "制作/0001_S0001_20261223-090211.mp4",
      platform: null,
      model: null,
      provider: null,
      tier: "draft",
      resolution: "720P横(16:9)",
    };
    expect(isManualUploadRecord(record)).toBe(false);
    expect(formatResolutionDisplay(record)).toEqual({
      isManual: false,
      badge: "720P",
      detail: "720P横(16:9)",
    });
  });

  it("keeps resolution for manually submitted platform tasks", () => {
    const record = {
      taskId: "t3",
      localFile: "制作/0001_S0003.mp4",
      platform: "xiaoyunque",
      model: "seedance2.0",
      provider: { profileId: "xyq-1", submitUrl: "https://example.com" },
      tier: "manual",
      resolution: "480p横(16:9)",
    };
    expect(isManualUploadRecord(record)).toBe(false);
    expect(formatResolutionDisplay(record)).toEqual({
      isManual: false,
      badge: "480P",
      detail: "480p横(16:9)",
    });
  });

  it("avoids duplicate detail text when resolution is already a short tag", () => {
    const record = {
      taskId: "t4",
      localFile: "制作/0001_S0004.mp4",
      platform: "qianwen",
      model: "wan2.6",
      provider: null,
      tier: "final",
      resolution: "720P",
    };
    expect(formatResolutionDisplay(record)).toEqual({
      isManual: false,
      badge: "720P",
      detail: "",
    });
  });
});

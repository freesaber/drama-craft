import { describe, expect, it } from "vitest";
import {
  groupSharedAssets,
  parseCharacterAssetBindings,
} from "./sharedAssets";
import type { SharedAssetFile } from "./types";

function file(
  relativePath: string,
  category: string,
  kind: SharedAssetFile["kind"],
): SharedAssetFile {
  return {
    name: relativePath.replace(/.*[/\\]/, ""),
    category,
    relativePath,
    kind,
    size: 100,
    modifiedAt: "2026-12-22T00:00:00Z",
  };
}

describe("parseCharacterAssetBindings", () => {
  it("extracts character file and voice bindings from assets.json", () => {
    const raw = JSON.stringify({
      schemaVersion: 2,
      assets: [
        {
          id: "C0001",
          type: "character",
          name: "秦墨",
          file: "公共素材/角色/秦墨.png",
          voice: "公共素材/音色/秦墨.mp3",
        },
        {
          id: "C0002",
          type: "character",
          name: "林汐",
          file: "公共素材\\角色\\林汐.jpg",
          voice: "",
        },
        {
          id: "A0001",
          type: "scene",
          name: "王宫大殿",
          file: "公共素材/场景/王宫大殿.png",
        },
      ],
    });
    expect(parseCharacterAssetBindings(raw)).toEqual([
      {
        id: "C0001",
        name: "秦墨",
        file: "公共素材/角色/秦墨.png",
        voice: "公共素材/音色/秦墨.mp3",
      },
      {
        id: "C0002",
        name: "林汐",
        file: "公共素材/角色/林汐.jpg",
        voice: undefined,
      },
    ]);
  });

  it("returns empty array for missing or invalid json", () => {
    expect(parseCharacterAssetBindings(null)).toEqual([]);
    expect(parseCharacterAssetBindings("{bad")).toEqual([]);
    expect(parseCharacterAssetBindings('{"assets": null}')).toEqual([]);
  });
});

describe("groupSharedAssets", () => {
  it("merges bound voice files into character cards and removes duplicate voice cards", () => {
    const assets: SharedAssetFile[] = [
      file("公共素材/角色/秦墨.png", "角色", "image"),
      file("公共素材/角色/林汐.jpg", "角色", "image"),
      file("公共素材/音色/秦墨_主音色.mp3", "音色", "audio"),
      file("公共素材/音色/旁白.mp3", "音色", "audio"),
      file("公共素材/场景/王宫大殿.png", "场景", "image"),
    ];
    const bindings = [
      {
        id: "C0001",
        name: "秦墨",
        file: "公共素材/角色/秦墨.png",
        voice: "公共素材/音色/秦墨_主音色.mp3",
      },
    ];

    const grouped = groupSharedAssets(assets, bindings);
    expect(grouped).toHaveLength(4);
    expect(grouped[0]).toMatchObject({
      key: "公共素材/角色/秦墨.png",
      characterId: "C0001",
      characterName: "秦墨",
      voice: "公共素材/音色/秦墨_主音色.mp3",
      isCharacter: true,
    });
    expect(grouped[1]).toMatchObject({
      key: "公共素材/角色/林汐.jpg",
      voice: undefined,
      isCharacter: true,
    });
    expect(grouped[2]).toMatchObject({
      key: "公共素材/音色/旁白.mp3",
      category: "音色",
      isCharacter: false,
    });
    expect(grouped[3]).toMatchObject({
      key: "公共素材/场景/王宫大殿.png",
      category: "场景",
      isCharacter: false,
    });
  });

  it("falls back to unique filename stem matching when assets.json has no binding", () => {
    const assets: SharedAssetFile[] = [
      file("公共素材/角色/秦墨.jpg", "角色", "image"),
      file("公共素材/音色/秦墨.mp3", "音色", "audio"),
    ];
    const grouped = groupSharedAssets(assets, []);
    expect(grouped).toHaveLength(1);
    expect(grouped[0]).toMatchObject({
      key: "公共素材/角色/秦墨.jpg",
      voice: "公共素材/音色/秦墨.mp3",
      isCharacter: true,
    });
  });

  it("keeps voice files separate if stem match is ambiguous", () => {
    const assets: SharedAssetFile[] = [
      file("公共素材/角色/秦墨.jpg", "角色", "image"),
      file("公共素材/音色/秦墨.mp3", "音色", "audio"),
      file("公共素材/音色/秦墨.wav", "音色", "audio"),
    ];
    const grouped = groupSharedAssets(assets, []);
    expect(grouped).toHaveLength(3);
    expect(grouped[0].voice).toBeUndefined();
  });

  it("preserves external voice paths from assets.json", () => {
    const assets: SharedAssetFile[] = [
      file("公共素材/角色/秦墨.jpg", "角色", "image"),
    ];
    const grouped = groupSharedAssets(assets, [
      {
        id: "C0001",
        name: "秦墨",
        file: "公共素材/角色/秦墨.jpg",
        voice: "D:/voices/qinmo.mp3",
      },
    ]);
    expect(grouped).toHaveLength(1);
    expect(grouped[0].voice).toBe("D:/voices/qinmo.mp3");
  });
});

import { describe, expect, it } from "vitest";
import { groupSharedAssets } from "./sharedAssets";
import type { AssetEntry, SharedAssetFile } from "./types";

function file(
  relativePath: string,
  category: string,
  kind: SharedAssetFile["kind"],
  extension = "",
): SharedAssetFile {
  const name = relativePath.replace(/.*[/\\]/, "");
  return {
    name,
    category,
    relativePath,
    kind,
    extension: extension || name.split(".").pop() || "",
    size: 1024,
    modifiedAt: "2026-12-23T09:00:00+08:00",
  };
}

describe("groupSharedAssets", () => {
  it("merges character voice and thumbnail from assets.json v3 and hides duplicate sidecars", () => {
    const files: SharedAssetFile[] = [
      file("公共素材/角色/秦墨.blend", "角色", "model", "blend"),
      file("公共素材/角色/秦墨.thumb.png", "角色", "image", "png"),
      file("公共素材/音色/秦墨_参考.wav", "音色", "audio", "wav"),
      file("公共素材/场景/王宫大殿.blend", "场景", "model", "blend"),
      file("公共素材/动作/点头.bvh", "动作", "motion", "bvh"),
    ];
    const entries: AssetEntry[] = [
      {
        id: "CHAR_QINMO",
        type: "character",
        name: "秦墨",
        file: "公共素材/角色/秦墨.blend",
        thumbnail: "公共素材/角色/秦墨.thumb.png",
        voice: { refPath: "公共素材/音色/秦墨_参考.wav" },
      },
    ];
    const items = groupSharedAssets(files, entries);
    expect(items).toHaveLength(3);
    expect(items[0]).toMatchObject({
      key: "公共素材/角色/秦墨.blend",
      isCharacter: true,
      thumbnail: "公共素材/角色/秦墨.thumb.png",
      voiceRef: "公共素材/音色/秦墨_参考.wav",
    });
    expect(items[1].key).toBe("公共素材/场景/王宫大殿.blend");
    expect(items[2].key).toBe("公共素材/动作/点头.bvh");
  });

  it("auto-pairs sibling .thumb.png and unique stem voice without assets.json", () => {
    const files: SharedAssetFile[] = [
      file("公共素材/角色/秦墨.glb", "角色", "model", "glb"),
      file("公共素材/角色/秦墨.thumb.png", "角色", "image", "png"),
      file("公共素材/音色/秦墨.mp3", "音色", "audio", "mp3"),
    ];
    const items = groupSharedAssets(files, []);
    expect(items).toHaveLength(1);
    const model = items.find((i) => i.file.kind === "model")!;
    expect(model.thumbnail).toBe("公共素材/角色/秦墨.thumb.png");
    expect(model.voiceRef).toBe("公共素材/音色/秦墨.mp3");
  });
});
